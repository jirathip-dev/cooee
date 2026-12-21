//! End-to-end crash isolation across named instances while retaining the shared generic monitoring log.

use std::{fs, net::TcpListener, path::Path, process::Command};

use cooee_core::{api::Status, ops::CrashRecord};

use crate::support::{Cooee, FakeShed, scratch, version};

fn trigger_fatal_bind(dir: &Path, shed: &Path, state: &Path, instance: &str) {
    let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = occupied.local_addr().unwrap().port();
    let root = dir.join("root");
    fs::create_dir_all(&root).unwrap();
    let q = |p: &Path| format!("{:?}", p.to_string_lossy());
    let toml = format!(
        "port = {port}\ndata = {}\nroots = [{}]\nshed = {}\nshed_dir = {}\nproviders = []\n",
        q(&dir.join("data")),
        q(&root),
        q(&shed.join("shed")),
        q(shed),
    );
    let config = dir.join("crash-config.toml");
    fs::write(&config, toml).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cooee"))
        .env("XDG_STATE_HOME", state)
        .arg("--instance")
        .arg(instance)
        .arg("--config")
        .arg(&config)
        .arg("serve")
        .output()
        .unwrap();
    assert!(!out.status.success(), "occupied port must fail");
}

#[test]
fn named_instance_crash_updates_only_its_status_and_retains_shared_monitoring_log() {
    let dir = scratch("api-ops-instances");
    let shed = FakeShed::start(&dir.join("shed"), version());
    let state = dir.join("shared-state");

    let default_srv = Cooee::unpaired_with(&dir.join("default"), &shed.dir, &state, None, "");
    let alpha = Cooee::unpaired_with(&dir.join("alpha"), &shed.dir, &state, Some("alpha"), "");
    let beta = Cooee::unpaired_with(&dir.join("beta"), &shed.dir, &state, Some("beta"), "");

    trigger_fatal_bind(&dir.join("alpha"), &shed.dir, &state, "alpha");

    let shared_jsonl = state.join("cooee").join("crashes.jsonl");
    let shared_text = fs::read_to_string(&shared_jsonl).unwrap();
    let shared_rec = CrashRecord::parse_line(&shared_text).unwrap();
    assert_eq!(shared_rec.instance.as_deref(), Some("alpha"));
    let expected_ts = shared_rec.at_ms().unwrap();
    assert!(expected_ts > 0);

    let alpha_status: Status = alpha.raw("GET", "/status", &[], b"").typed();
    let beta_status: Status = beta.raw("GET", "/status", &[], b"").typed();
    let default_status: Status = default_srv.raw("GET", "/status", &[], b"").typed();

    assert_eq!(alpha_status.crashed, expected_ts);
    assert_eq!(beta_status.crashed, 0);
    assert_eq!(default_status.crashed, 0);
}
