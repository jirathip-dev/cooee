//! Observability end-to-end: root `GET /status` heartbeat, `crashes.jsonl`, and signed `POST /hooks/alerts`.

use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::Command,
};

use cooee_core::{
    api::Status,
    ops::{ALERT_WEBHOOK_SECRET, CrashKind, CrashRecord, parse_rfc3339_ms, sign},
};
use serde_json::{Value, json};

use crate::{
    served,
    support::{FakeShed, scratch, version},
};

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn raw_post(port: u16, path: &str, headers: &[(&str, &str)], body: &[u8]) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "POST {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\n").unwrap();
    for (k, v) in headers {
        write!(s, "{k}: {v}\r\n").unwrap();
    }
    write!(s, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
    s.write_all(body).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let (head, rest) = out.split_once("\r\n\r\n").unwrap_or((&out, ""));
    let code = head[9..12].parse().unwrap();
    (code, rest.to_owned())
}

fn set_secret(data: &Path, name: &str, value: &str) {
    cooee_core::write_private(&data.join("secrets").join(name), value.as_bytes()).unwrap();
}

fn sorted_keys(v: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    keys
}

#[test]
fn root_status_exposes_generic_heartbeat_and_reflects_crashes_jsonl() {
    let (cooee, _shed) = served("api-ops-status", "");
    let root = cooee.raw("GET", "/status", &[], b"");
    assert_eq!(root.status, 200, "{}", root.text());
    let beat: Value = serde_json::from_slice(&root.body).unwrap();
    assert_eq!(
        sorted_keys(&beat),
        [
            "crashed",
            "message",
            "now",
            "ok",
            "paired",
            "service",
            "started",
            "started_at",
            "status",
            "version",
        ]
    );
    assert_eq!(beat["service"], "cooee");
    assert_eq!(beat["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(beat["status"], "ok");
    assert_eq!(beat["message"], "");
    assert_eq!(beat["crashed"], 0);
    let started_at = beat["started_at"].as_str().unwrap();
    assert!(parse_rfc3339_ms(started_at).is_some(), "{started_at}");

    let again: Status = cooee.raw("GET", "/status", &[], b"").typed();
    assert_eq!(again.started_at, started_at);
    assert_eq!(again.service, "cooee");

    let foreign = cooee.raw("GET", "/status", &[("Host", "evil.example")], b"");
    assert_eq!(foreign.status, 403);

    let dir = cooee.config.parent().unwrap();
    let jsonl = dir.join("state").join("cooee").join("crashes.jsonl");
    let rec = CrashRecord::new(
        CrashKind::Panic,
        1_797_239_523_000,
        env!("CARGO_PKG_VERSION"),
        Some("src/hub.rs:42"),
        "simulated crash",
        Some("backtrace"),
        99,
    );
    fs::create_dir_all(jsonl.parent().unwrap()).unwrap();
    fs::write(&jsonl, rec.to_json_line()).unwrap();

    let after_root: Status = cooee.raw("GET", "/status", &[], b"").typed();
    assert_eq!(after_root.crashed, 1_797_239_523_000);
    let after_api: Status = cooee.typed("/status");
    assert_eq!(after_api.crashed, 1_797_239_523_000);
}

#[test]
fn fatal_serve_failure_appends_crash_record_to_state_jsonl() {
    let dir = scratch("api-ops-fatal");
    let shed = FakeShed::start(&dir.join("shed"), version());
    let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = occupied.local_addr().unwrap().port();
    let root = dir.join("root");
    fs::create_dir_all(&root).unwrap();
    let q = |p: &Path| format!("{:?}", p.to_string_lossy());
    let toml = format!(
        "port = {port}\ndata = {}\nroots = [{}]\nshed = {}\nshed_dir = {}\nproviders = []\n",
        q(&dir.join("data")),
        q(&root),
        q(&shed.dir.join("shed")),
        q(&shed.dir),
    );
    let config = dir.join("config.toml");
    fs::write(&config, toml).unwrap();
    let state = dir.join("state");
    let out = Command::new(env!("CARGO_BIN_EXE_cooee"))
        .env("XDG_STATE_HOME", &state)
        .arg("--config")
        .arg(&config)
        .arg("serve")
        .output()
        .unwrap();
    assert!(!out.status.success(), "binding an occupied port must fail");

    let jsonl = state.join("cooee").join("crashes.jsonl");
    let text = fs::read_to_string(&jsonl).unwrap();
    let raw: Value = serde_json::from_str(text.trim()).unwrap();
    assert_eq!(
        sorted_keys(&raw),
        [
            "at",
            "fingerprint",
            "kind",
            "message",
            "pid",
            "service",
            "title",
            "version",
        ]
    );
    let rec = CrashRecord::parse_line(&text).unwrap();
    assert_eq!(rec.kind, CrashKind::Crash);
    assert_eq!(rec.service, "cooee");
    assert_eq!(rec.fingerprint.as_deref(), Some("cooee-server:serve"));
    assert_eq!(rec.version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
}

fn sample_event(kind: &str, host: &str, check: Option<&str>, status: &str, msg: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "kind": kind,
        "host": host,
        "check": check,
        "status": status,
        "message": msg,
        "at": "2026-12-20T00:00:00Z"
    }))
    .unwrap()
}

#[test]
fn alerts_webhook_enforces_secret_gate_and_hmac() {
    let hooks_port = free_port();
    let extra = format!(
        "[hooks]\nbind = \"127.0.0.1:{hooks_port}\"\nurl = \"https://mac.example/hooks/github\"\n"
    );
    let (cooee, _shed) = served("api-alerts-auth", &extra);
    let data = cooee.config.parent().unwrap().join("data");
    let signal = sample_event(
        "signal",
        "mini",
        Some("svc/src/main.rs:212"),
        "down",
        "panic at src/main.rs:212",
    );

    assert_eq!(cooee.raw("POST", "/hooks/alerts", &[], &signal).status, 503);
    assert_eq!(raw_post(hooks_port, "/hooks/alerts", &[], &signal).0, 503);

    set_secret(&data, ALERT_WEBHOOK_SECRET, "top-secret");
    let sig = sign(b"top-secret", &signal);
    let foreign = cooee.raw(
        "POST",
        "/hooks/alerts",
        &[("Host", "evil.example"), ("X-Signature-256", &sig)],
        &signal,
    );
    assert_eq!(foreign.status, 403);

    let bad = cooee.raw(
        "POST",
        "/hooks/alerts",
        &[("X-Signature-256", "sha256=deadbeef")],
        &signal,
    );
    assert_eq!(bad.status, 401, "{}", bad.text());
    assert_eq!(
        raw_post(
            hooks_port,
            "/hooks/alerts",
            &[("X-Signature-256", "sha256=00")],
            &signal
        )
        .0,
        401
    );
}

fn signed_post(cooee: &crate::support::Cooee, secret: &[u8], body: &[u8]) -> (u16, String) {
    let sig = sign(secret, body);
    let r = cooee.raw("POST", "/hooks/alerts", &[("X-Signature-256", &sig)], body);
    (r.status, r.text())
}

#[test]
fn alerts_webhook_delivers_structured_batch_generic_and_alive_payloads() {
    let hooks_port = free_port();
    let extra = format!(
        "[hooks]\nbind = \"127.0.0.1:{hooks_port}\"\nurl = \"https://mac.example/hooks/github\"\n"
    );
    let (cooee, _shed) = served("api-alerts-deliver", &extra);
    let data = cooee.config.parent().unwrap().join("data");
    set_secret(&data, ALERT_WEBHOOK_SECRET, "top-secret");

    let alive = sample_event("alive", "mini", None, "up", "2 hosts, 0 down");
    assert_eq!(
        signed_post(&cooee, b"top-secret", &alive),
        (200, "alive".into())
    );

    let signal = sample_event(
        "signal",
        "mini",
        Some("svc/src/main.rs:212"),
        "down",
        "panic",
    );
    assert_eq!(signed_post(&cooee, b"top-secret", &signal).0, 202);
    assert_eq!(
        signed_post(&cooee, b"top-secret", &signal),
        (200, "seen".into())
    );

    let check = sample_event("check", "mini", Some("disk"), "down", "95% used");
    let sig_check = sign(b"top-secret", &check);
    let (code, body) = raw_post(
        hooks_port,
        "/hooks/alerts",
        &[("X-Signature-256", &sig_check)],
        &check,
    );
    assert_eq!(code, 202, "{body}");

    let host = sample_event("host", "boat", None, "down", "unreachable");
    assert_eq!(signed_post(&cooee, b"top-secret", &host).0, 202);

    let batch = serde_json::to_vec(&json!({
        "kind": "batch",
        "summary": "mini/disk down",
        "changes": [
            {"kind": "check", "host": "mini", "check": "disk", "status": "down", "message": "95%", "at": "2026-12-20T00:00:00Z"},
            {"kind": "signal", "host": "mini", "check": "cooee/fp", "status": "down", "message": "panic", "at": "2026-12-20T00:00:00Z"}
        ],
        "at": "2026-12-20T00:00:30Z"
    }))
    .unwrap();
    assert_eq!(signed_post(&cooee, b"top-secret", &batch).0, 202);

    let generic = serde_json::to_vec(&json!({
        "title": "High latency",
        "message": "p99 > 2s on api-1",
        "status": "firing",
        "source": "grafana"
    }))
    .unwrap();
    assert_eq!(signed_post(&cooee, b"top-secret", &generic).0, 202);
}
