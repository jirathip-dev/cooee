//! Shed Terminal routes: every endpoint requires a per-device passkey unlock (`POST /terminals/unlock`),
//! another paired device stays locked, and agent terminals remain read-only once unlocked.

use std::io::BufRead;

use cooee_core::{
    api::{DeviceRow, Said, TerminalNamed, TerminalScreen, TerminalShell},
    shed_proto::Method,
};
use serde_json::json;

use crate::{
    served,
    support::{Authenticator, Cooee, FakeShed},
};

fn install_terminals(shed: &FakeShed) {
    shed.handle(Method::Get, |_, p| {
        let name = p
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let labels = if name.starts_with("owner-") {
            json!({ "cooee": "1", "cooee.owner": "1" })
        } else if name.starts_with("login-") {
            json!({ "cooee-login": "1" })
        } else {
            json!({ "cooee": "1" })
        };
        Ok(json!({
            "name": name, "labels": labels, "cwd": "/", "cmd": [], "keep": false,
            "state": "running", "flow": { "state": "running", "since": 0, "row": "" },
            "exit": null, "pid": 1, "reported": null, "acp": null,
        }))
    });
}

fn assert_all_routes_locked(cooee: &Cooee) {
    for (method, path, body) in [
        ("GET", "/terminals", json!({})),
        ("POST", "/terminals/shell", json!({})),
        ("POST", "/terminals/owner-1/input", json!({ "text": "ls" })),
        (
            "POST",
            "/terminals/owner-1/keys",
            json!({ "keys": ["enter"] }),
        ),
        (
            "POST",
            "/terminals/owner-1/resize",
            json!({ "cols": 80, "rows": 24 }),
        ),
        ("POST", "/terminals/owner-1/close", json!({})),
        ("GET", "/terminals/owner-1/screen", json!({})),
        ("GET", "/terminals/owner-1/watch", json!({})),
    ] {
        let r = cooee.send(method, path, &[], &body);
        assert_eq!(r.status, 403, "{method} {path}: {}", r.text());
        assert!(r.text().contains("Unlock with the passkey first."));
    }
}

#[test]
fn terminals_stay_locked_until_this_device_unlocks_with_a_passkey() {
    let (cooee, shed) = served("api-terminals-lock", "");
    install_terminals(&shed);
    let mut other = cooee.stranger();
    other.cookie = format!("cooee={}", other.pair().expect("pair second device"));

    // Every terminal route refuses a paired device with 403 until unlocked.
    assert_all_routes_locked(&cooee);

    // Unlocking with an unknown passkey fails; saving the passkey then unlocking succeeds.
    let auth = Authenticator::new(&cooee);
    assert_eq!(
        cooee
            .send("POST", "/terminals/unlock", &[], &auth.get(&cooee))
            .status,
        403
    );
    assert_eq!(cooee.send("GET", "/terminals", &[], &json!({})).status, 403);
    auth.save(&cooee);
    let said: Said = cooee.post("/terminals/unlock", &auth.get(&cooee));
    assert_eq!(said.text, "unlocked");

    // Unlocked device can list, start a shell, inspect its screen, and close it.
    let listed: Vec<TerminalShell> = cooee.typed("/terminals");
    assert_eq!(listed.len(), 0);
    let started: TerminalNamed = cooee.post("/terminals/shell", &json!({}));
    assert!(started.terminal.starts_with("owner-"), "{started:?}");
    let _: TerminalScreen = cooee.typed(&format!("/terminals/{}/screen", started.terminal));
    let r = cooee.send(
        "POST",
        &format!("/terminals/{}/close", started.terminal),
        &[],
        &json!({}),
    );
    assert_eq!(r.status, 200, "{}", r.text());

    // Another paired device stays locked; agent terminals are read-only; login helpers are hidden.
    let r = other.send("GET", "/terminals", &[], &json!({}));
    assert_eq!(r.status, 403, "other device stays locked: {}", r.text());
    let r = cooee.send(
        "POST",
        "/terminals/agent-1/input",
        &[],
        &json!({ "text": "rm -rf /" }),
    );
    assert_eq!(r.status, 403, "{}", r.text());
    assert!(r.text().contains("Read-only"), "{}", r.text());
    assert_eq!(
        cooee
            .send("GET", "/terminals/login-1/screen", &[], &json!({}))
            .status,
        404
    );
    assert_eq!(
        cooee
            .send("POST", "/terminals/login-1/close", &[], &json!({}))
            .status,
        404
    );
}

#[test]
fn removing_a_device_revokes_its_terminal_unlock_and_closes_watch_with_locked() {
    let (cooee, shed) = served("api-terminals-revoke", "");
    install_terminals(&shed);
    let mut other = cooee.stranger();
    other.cookie = format!("cooee={}", other.pair().expect("pair second device"));

    let auth = Authenticator::new(&cooee);
    auth.save(&cooee);
    let _: Said = other.post("/terminals/unlock", &auth.get(&other));
    let started: TerminalNamed = other.post("/terminals/shell", &json!({}));

    // Open a live screen watch stream as `other` and verify initial output flows.
    let mut sse = other.sse(&format!("/terminals/{}/watch", started.terminal), "");
    shed.with(|w| w.write(&started.terminal, "initial prompt\n"));
    let mut got_screen = false;
    let mut line = String::new();
    while sse.read_line(&mut line).unwrap() > 0 {
        if line.starts_with("event: screen") {
            got_screen = true;
        }
        if got_screen && line.trim().is_empty() {
            break;
        }
        line.clear();
    }
    assert!(got_screen, "expected initial screen update");

    // Removing `other` revokes its terminal unlock; the next watch update sends `locked` and ends the stream.
    let devices: Vec<DeviceRow> = cooee.typed("/devices");
    let other_id = devices
        .into_iter()
        .find(|d| !d.me)
        .expect("other device")
        .id;
    let _: Said = cooee.post("/devices/remove", &json!({ "id": other_id }));

    shed.with(|w| w.write(&started.terminal, "secret-after-removal\n"));
    let mut tail = String::new();
    let mut chunk = String::new();
    while sse.read_line(&mut chunk).unwrap() > 0 {
        tail.push_str(&chunk);
        chunk.clear();
    }
    assert!(
        tail.contains("event: locked"),
        "expected locked frame: {tail}"
    );
    assert!(
        !tail.contains("secret-after-removal"),
        "leaked screen after lock revocation: {tail}"
    );
    assert_eq!(other.send("GET", "/terminals", &[], &json!({})).status, 401);
}
