//! Settings files as the whole crate reads and saves them.

use crate::agents::{Agent, Consolidate};
use crate::chief::{Carded, Change};
use crate::mcp::Pick;

#[test]
fn toml_text_keeps_false_and_empty_lists() {
    let a = Agent {
        name: "Ada".to_owned(),
        consolidate: Some(Consolidate {
            on: false,
            ..Consolidate::default()
        }),
        mcp: vec![Pick {
            server: "flights".to_owned(),
            tools: Some(Vec::new()),
            account: None,
        }],
        ..Agent::default()
    };
    let text = crate::toml_text(&serde_json::to_value(&a).unwrap());
    let back: Agent = toml::from_str(&text).unwrap();
    assert!(!back.consolidate.unwrap().on, "{text}");
    assert_eq!(back.mcp[0].tools, Some(Vec::new()), "{text}");
}

#[test]
fn a_legacy_blocks_key_reads_as_cards_and_saves_as_cards() {
    let a: Agent = toml::from_str("name = \"Ada\"\nblocks = \"none\"\n").unwrap();
    assert_eq!(a.cards.as_deref(), Some("none"));
    let text = crate::toml_text(&serde_json::to_value(&a).unwrap());
    assert!(
        text.contains("cards = \"none\"") && !text.contains("blocks"),
        "{text}"
    );
}

#[test]
fn config_card_can_turn_auto_update_off_but_not_set_a_program_or_trust_key() {
    let dir = std::env::temp_dir().join(format!("cooee-root-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, "auto_update = true\n").unwrap();
    let set = serde_json::json!({ "auto_update": false });
    let card = Carded::config(&path, set.as_object().unwrap(), &[]).unwrap();
    for key in [
        "mcp",
        "shed",
        "update_key",
        "bind",
        "allowed_hosts",
        "roots",
        "providers",
        "data",
        "skill_index",
        "approval_expiry_minutes",
        "no_such_key",
    ] {
        let set = serde_json::json!({ key: "x" });
        let refused = Carded::config(&path, set.as_object().unwrap(), &[]).unwrap_err();
        assert!(refused.starts_with("BAD_KEY"), "{refused}");
        let unset = Carded::config(&path, &serde_json::Map::new(), &[key.to_owned()]);
        assert!(unset.is_err(), "{key}");
    }
    std::fs::remove_dir_all(&dir).ok();
    let Change::File { text, .. } = card.change else {
        panic!("not a file change")
    };
    let config: crate::Config = toml::from_str(&text).unwrap();
    assert!(!config.auto_update, "{text}");
}
