//! Rooms, Settings › Folders and › Storage, the app's timings and Chief's MCP calls.

use std::{fs, path::PathBuf};

use cooee_core::{
    Summary,
    api::{Created, Home, Listing, Pruned, Said},
    storage::Storage,
};
use serde_json::{Value, json};

use crate::{
    support::{Cooee, FakeShed, scratch, version},
    threads::eventually,
};

/// `cooee serve` with personas Ada, Bo and Cy on `fake-acp`, whose agents start.
fn with_personas(name: &str) -> (Cooee, FakeShed) {
    let dir = scratch(name);
    for n in ["Ada", "Bo", "Cy"] {
        let home = dir.join("agents").join(n.to_lowercase());
        fs::create_dir_all(&home).unwrap();
        let toml = format!("name = \"{n}\"\nagent = \"fake-acp\"\n");
        fs::write(home.join("agent.toml"), toml).unwrap();
        fs::write(home.join("INSTRUCTIONS.md"), "").unwrap();
    }
    let shed = FakeShed::start(&dir.join("shed"), version());
    shed.acp();
    (Cooee::start(&dir, &shed.dir, ""), shed)
}

#[test]
fn a_room_seats_its_members_and_takes_one_more_or_one_less() {
    let (cooee, _shed) = with_personas("api-rooms");
    let home: Home = cooee.typed("/home");
    let ids: Vec<&str> = home
        .personas
        .iter()
        .map(|p| p.persona.id.as_str())
        .collect();
    assert!(ids.contains(&"ada") && ids.contains(&"bo"), "{ids:?}");
    let new = json!({ "members": ["ada", "bo"], "random_id": "room-1" });
    let room: Created = cooee.post("/rooms", &new);
    eventually(|| {
        let list: Vec<Summary> = cooee.typed("/threads");
        list.iter().any(|t| t.id == room.id && t.members.len() == 2)
    });
    let path = format!("/threads/{}/members", room.id);
    let seated: Vec<String> = cooee.post(&path, &json!({ "persona": "cy" }));
    assert_eq!(seated, ["ada", "bo", "cy"]);
    let left: Vec<String> = cooee.post(&path, &json!({ "persona": "cy", "remove": true }));
    assert_eq!(left, ["ada", "bo"]);
    let r = cooee.send(
        "POST",
        "/rooms",
        &[],
        &json!({ "members": ["ada"], "random_id": "room-2" }),
    );
    assert_eq!(r.status, 400, "a room needs two members: {}", r.text());
}

#[test]
fn folders_list_roots_and_make_a_new_folder() {
    let (cooee, _shed) = with_personas("api-folders");
    let root = cooee.config.with_file_name("root");
    let listing: Listing = cooee.typed(&format!("/folders?path={}", root.display()));
    assert!(listing.dirs.contains(&"project".to_owned()), "{listing:?}");
    assert_eq!(listing.roots.len(), 1);
    let made: PathBuf = cooee.post("/folders/new", &json!({ "parent": root, "name": "fresh" }));
    assert!(made.ends_with("fresh") && made.is_dir());
    let extra = cooee.config.with_file_name("extra");
    fs::create_dir_all(&extra).unwrap();
    let r = cooee.send("POST", "/roots", &[], &json!({ "path": extra }));
    assert_eq!(
        r.status,
        400,
        "a root is a folder in the home folder: {}",
        r.text()
    );
    assert!(r.text().contains("home folder"), "{}", r.text());
    let r = cooee.send(
        "POST",
        "/folders/new",
        &[],
        &json!({ "parent": "/", "name": "nope" }),
    );
    assert_eq!(r.status, 400, "outside a root: {}", r.text());
}

#[test]
fn storage_reports_and_prunes_typed() {
    let (cooee, _shed) = with_personas("api-storage");
    let _: Storage = cooee.typed("/storage");
    let pruned: Pruned = cooee.post("/storage/prune", &json!({}));
    assert_eq!(pruned.pruned, cooee_core::storage::Retained::default());
}

#[test]
fn an_app_timing_is_taken_and_a_strange_one_refused() {
    let (cooee, _shed) = with_personas("api-perf");
    let ok: Said = cooee.post("/perf", &json!({ "name": "tap", "ms": 40 }));
    assert_eq!(ok.text, "ok");
    let _: Said = cooee.post("/perf", &json!({ "name": "fresh sheet queue", "ms": 300 }));
    let r = cooee.send(
        "POST",
        "/perf",
        &[],
        &json!({ "name": "nonsense", "ms": 1 }),
    );
    assert_eq!(r.status, 400);
    let r = cooee.send(
        "POST",
        "/perf",
        &[],
        &json!({ "name": "tap", "ms": 700_000 }),
    );
    assert_eq!(r.status, 400);
}

#[test]
fn chiefs_mcp_calls_need_its_threads_token() {
    let (cooee, _shed) = with_personas("api-chief");
    let mut stranger = cooee.stranger();
    stranger.cookie.clear();
    let ask = json!({ "thread": "nope", "server": { "tool": "persona_list", "arguments": {} } });
    let auth = [("Authorization", "Bearer wrong")];
    let r = stranger.send("POST", "/mcp/agent/chief/tools", &auth, &ask);
    assert_eq!(r.status, 200, "open past the gate: {}", r.text());
    assert_eq!(r.typed::<Vec<Value>>(), Vec::<Value>::new());
    let r = stranger.send("POST", "/mcp/agent/chief", &auth, &ask);
    assert_ne!(r.status, 200, "{}", r.text());
    let r = stranger.get("/storage");
    assert_eq!(r.status, 401, "the rest is behind the gate");
}
