use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use cooee_core::{Config, Item, Providers, Shed, disk};
use serde_json::json;

use super::{
    super::{Seed, tests::scratch},
    *,
};

const TOML: &str = "name = \"Ada\"\nagent = \"x\"\nmain = \"t\"\n";
const FILES: [(&str, &str); 3] = [
    ("agent.toml", TOML),
    ("INSTRUCTIONS.md", "old"),
    ("CHARACTER.md", "calm"),
];

pub(in crate::hub) fn opened(name: &str) -> (PathBuf, Arc<Hub>) {
    let dir = scratch(name);
    drop(agents::make(&dir.join("config"), "ada", &FILES).unwrap());
    let meta = json!({ "format": 1, "thread": { "id": "t", "title": "t", "messages": [], "terminal": "cooee-t", "profile": "ada" } });
    fs::write(dir.join("data/threads/t.json"), meta.to_string()).unwrap();
    fs::write(dir.join("data/threads/t.jsonl"), "").unwrap();
    let config = Config {
        path: Some(dir.join("config/config.toml")),
        ..Config::default()
    };
    let hub = Hub::open(Seed {
        shed: Shed::new(Some(&dir.join("no-shed-dir"))),
        providers: Providers::default(),
        data: &dir.join("data"),
        config: &config,
    })
    .unwrap();
    (dir, hub)
}

pub(in crate::hub) fn carded(hub: &Hub) -> u64 {
    let token = cooee_core::mcp::token(&hub.areas.grants.mcp_key, "t");
    let u = Update {
        instructions: Some("new".to_owned()),
        ..Update::default()
    };
    hub.update_persona("t", &token, &u).unwrap();
    hub.slice("t", None, 10, 0)
        .unwrap()
        .items
        .last()
        .unwrap()
        .id
}

pub(in crate::hub) fn approved(hub: &Hub, item: u64) -> String {
    let answered: Item = hub
        .approve("t", item, "approve", None, "me")
        .unwrap()
        .unwrap();
    match answered.body {
        Body::Approval { card, .. } => card.line.unwrap(),
        other => panic!("not a card: {other:?}"),
    }
}

fn text(bot: &Path, file: &str) -> String {
    fs::read_to_string(bot.join(file)).unwrap()
}

#[test]
fn a_persona_card_saves_what_it_showed() {
    let (dir, hub) = opened("persona-card");
    let line = approved(&hub, carded(&hub));
    assert_eq!(line, "updated Instructions");
    let bot = dir.join("config/agents/ada");
    assert_eq!(text(&bot, "INSTRUCTIONS.md"), "new");
    assert_eq!(text(&bot, "CHARACTER.md"), "calm");
}

#[test]
fn a_persona_card_never_undoes_an_edit_made_since() {
    let (dir, hub) = opened("persona-card-old");
    let bot = dir.join("config/agents/ada");
    for file in ["INSTRUCTIONS.md", "CHARACTER.md"] {
        let card = carded(&hub);
        fs::write(bot.join(file), "the owner's").unwrap();
        let line = approved(&hub, card);
        assert!(line.contains("nothing was written"), "{line}");
        assert_eq!(text(&bot, file), "the owner's");
        assert_ne!(text(&bot, "INSTRUCTIONS.md"), "new");
    }
}

#[test]
fn a_persona_card_never_lands_in_a_bot_that_took_the_id() {
    let (dir, hub) = opened("persona-card-replaced");
    let config = dir.join("config");
    let bot = config.join("agents/ada");
    let files = FILES.map(|(f, _)| bot.join(f));
    let made = files
        .each_ref()
        .map(|f| fs::metadata(f).unwrap().modified().unwrap());
    let was = disk::version(&files);
    let card = carded(&hub);
    fs::rename(&bot, dir.join("away")).unwrap();
    drop(agents::make(&config, "ada", &FILES).unwrap());
    for (file, at) in files.iter().zip(made) {
        let file = fs::File::options().write(true).open(file).unwrap();
        file.set_modified(at).unwrap();
    }
    assert_eq!(disk::version(&files), was);
    let line = approved(&hub, card);
    assert!(line.contains("nothing was written"), "{line}");
    assert_eq!(text(&bot, "INSTRUCTIONS.md"), "old");
}
