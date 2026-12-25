use std::fs;

use cooee_core::{Config, Shed, chief};
use serde_json::json;

use super::super::tests::scratch;
use super::super::*;

#[test]
fn a_hand_off_that_fails_says_so_in_chiefs_chat() {
    let dir = scratch("hand-off-fails");
    let server = shed_client::fake::Server::start().unwrap();
    for (id, more) in [
        ("leto", "mode = \"hand-off\"\n"),
        (chief::ID, "role = \"chief\"\n"),
    ] {
        let toml = dir.join("config/agents").join(id).join("agent.toml");
        fs::create_dir_all(toml.parent().unwrap()).unwrap();
        fs::write(&toml, format!("name = \"{id}\"\nagent = \"x\"\n{more}")).unwrap();
    }
    let meta = json!({ "format": 1, "thread": { "id": "c", "title": "c", "messages": [], "terminal": "cooee-c",
        "profile": chief::ID, "agent": "x" } });
    fs::write(dir.join("data/threads/c.json"), meta.to_string()).unwrap();
    fs::write(dir.join("data/threads/c.jsonl"), "").unwrap();
    let config = Config {
        path: Some(dir.join("config/config.toml")),
        ..Config::default()
    };
    let hub = Hub::open(Seed {
        shed: Shed::new(Some(server.socket().parent().unwrap())),
        providers: cooee_core::Providers::default(),
        data: &dir.join("data"),
        config: &config,
    })
    .unwrap();
    for _ in 0..2 {
        hub.send("c", "@leto book a table", "r1", &[], None)
            .unwrap();
    }
    let items = hub.slice("c", None, 50, 0).unwrap().items;
    let said = format!("{items:?}");
    assert!(
        items.len() == 2 && said.contains("leto can't start"),
        "{said}"
    );
    assert!(said.contains("aside: true"), "starts no turn here: {said}");
}
