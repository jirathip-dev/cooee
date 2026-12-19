//! `cooee send` against a served instance: it reaches the thread through `/api/v1` and `--wait` reads the reply.

use std::{
    fs,
    process::{Command, Stdio},
};

use cooee_core::{Body, Item};
use serde_json::Value;

use crate::{
    support::Cooee,
    threads::{chat, create, eventually, item, yours},
};

/// Points the config at the port `cooee` was served on (it was written with `port = 0`).
fn at_served_port(cooee: &Cooee) {
    let port = cooee.addr.rsplit(':').next().unwrap();
    let toml = fs::read_to_string(&cooee.config).unwrap();
    let toml = toml.replace("port = 0\n", &format!("port = {port}\n"));
    fs::write(&cooee.config, toml).unwrap();
}

fn replied(i: &Item, said: &str) -> bool {
    matches!(&i.body, Body::Agent { text, .. } if text == said)
}

#[test]
fn send_posts_to_the_thread_and_wait_prints_the_agents_reply() {
    let (cooee, shed) = chat("api-send-cli");
    at_served_port(&cooee);
    let id = create(&cooee, "first");
    shed.reply(&id, "ok");
    item(&cooee, &id, |i| replied(i, "ok"));
    assert_eq!(cooee.cli(&["send", &id, "no wait"]), "");
    item(&cooee, &id, |i| yours(i, "no wait"));
    eventually(|| shed.prompts(&id).len() == 2);
    shed.reply(&id, "noted");
    item(&cooee, &id, |i| replied(i, "noted"));
    let child = Command::new(env!("CARGO_BIN_EXE_cooee"))
        .arg("--config")
        .arg(&cooee.config)
        .args(["send", &id, "ping", "--wait", "--json", "--timeout", "20"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    eventually(|| shed.prompts(&id).len() == 3);
    shed.reply(&id, "pong");
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let said: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(said["thread"], id.as_str(), "{said}");
    assert_eq!(said["state"], "done", "{said}");
    assert_eq!(said["reply"], "pong", "{said}");
}
