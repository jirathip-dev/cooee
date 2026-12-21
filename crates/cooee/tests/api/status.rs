//! `/health`, `/status`, the gate, gzip and `ETag`s.

use std::{process::Command, sync::mpsc, thread, time::Duration};

use cooee_core::api::{Health, Status};

use crate::{
    served,
    support::{Cooee, FakeShed, Server, scratch, version},
};

#[test]
fn status_is_open_and_says_whether_the_device_is_paired() {
    let (mut cooee, _shed) = served("api-status", "");
    let health: Health = cooee.typed("/health");
    assert!(health.ok);
    let paired: Status = cooee.typed("/status");
    assert!(paired.ok && paired.paired, "{paired:?}");
    assert!(paired.started > 0 && paired.now >= paired.started);
    cooee.cookie.clear();
    let stranger: Status = cooee.typed("/status");
    assert!(!stranger.paired);
    assert_eq!(stranger.started, paired.started);
}

#[test]
fn the_gate_refuses_a_foreign_host_and_an_unpaired_call() {
    let (mut cooee, _shed) = served("api-gate", "");
    let foreign = cooee.raw("GET", "/api/v1/status", &[("Host", "evil.example")], b"");
    assert_eq!(foreign.status, 403, "{}", foreign.text());
    assert_eq!(foreign.header("cooee-error"), Some("1"));
    cooee.cookie = "cooee=nope".to_owned();
    let r = cooee.get("/pair/asks");
    assert_eq!(r.status, 401, "{}", r.text());
    assert!(r.text().contains("cooee pair"), "{}", r.text());
    let r = cooee.raw("GET", "/screens/home", &[], b"");
    assert_eq!(
        r.status,
        401,
        "no screens, and no way past the gate: {}",
        r.text()
    );
}

#[test]
fn an_unknown_path_is_not_found_and_a_bad_body_is_a_bad_request() {
    let (cooee, _shed) = served("api-errors", "");
    let r = cooee.get("/no/such/thing");
    assert_eq!(r.status, 404);
    let raw = cooee.raw(
        "POST",
        "/api/v1/pair",
        &[
            ("Content-Type", "application/json"),
            ("Cookie", &cooee.cookie),
        ],
        b"{not json",
    );
    assert_eq!(raw.status, 400, "{}", raw.text());
    let form = cooee.raw(
        "POST",
        "/api/v1/pair",
        &[("Content-Type", "text/plain")],
        b"code=1",
    );
    assert_eq!(form.status, 400, "{}", form.text());
}

#[test]
fn a_typed_get_carries_an_etag_that_revalidates() {
    let (cooee, _shed) = served("api-etag", "");
    let r = cooee.get("/health");
    let tag = r.header("etag").expect("an etag").to_owned();
    let again = cooee.raw("GET", "/api/v1/health", &[("If-None-Match", &tag)], b"");
    assert_eq!(again.status, 304, "{}", again.head);
}

/// The harness: a fake shed's server stops with its last handle, closing every connection cooee made to it. A
/// handler holding the server kept each test's shed (and its sockets) open until the run hit the open-files limit.
#[test]
fn a_fake_shed_stops_when_its_last_handle_goes() {
    let (cooee, shed) = served("api-shed-drop", "");
    let _: Status = cooee.typed("/status");
    let socket = shed.dir.join("shed.sock");
    assert!(socket.exists(), "{}", socket.display());
    drop(cooee);
    drop(shed);
    assert!(!socket.exists(), "the fake shed outlived its last handle");
}

/// The binary the other API tests serve in-process: `cooee serve` answers, `cooee pair` pairs a device, and
/// `SIGTERM` stops it cleanly.
#[test]
fn the_binary_serves_pairs_with_cooee_pair_and_stops_on_sigterm() {
    let dir = scratch("api-binary");
    let shed = FakeShed::start(&dir.join("shed"), version());
    let mut cooee = Cooee::spawned(&dir, &shed.dir, "");
    assert!(cooee.pair_by_cli);
    let status: Status = cooee.typed("/status");
    assert!(status.paired, "{status:?}");
    let Some(Server::Child(mut child)) = cooee.server.take() else {
        panic!("`cooee serve` is a child");
    };
    let pid = child.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-TERM", &pid])
            .status()
            .unwrap()
            .success()
    );
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || tx.send(child.wait()).ok());
    let exited = rx
        .recv_timeout(Duration::from_secs(20))
        .expect("SIGTERM did not stop `cooee serve`")
        .unwrap();
    Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stderr(std::process::Stdio::null())
        .status()
        .ok();
    assert!(exited.success(), "{exited:?}");
}
