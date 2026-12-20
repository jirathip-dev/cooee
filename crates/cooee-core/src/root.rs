pub use crate::birds::{BirdMood, BirdSpecies, PersonaBird};
pub use crate::bytes::{random, sha256, write_private};
pub use crate::chat::{
    Answer, Asked, Body, Card, CardKind, Change, Chart, ChartKind, Chat, ChatCard, Choice,
    ChoiceOption, Field, Form, Input, Item, Persona, Series, Summary, Table, Turn, Via,
};
pub use crate::config::{Apns, ApnsEnv, Config, ConfigError, Perf, env_var, save_roots};
pub use crate::devices::{Asking, Claim, Credential, Device, Devices, Peek, label};
pub use crate::login::{Spec, links, redact};
pub use crate::profiles::Profile;
pub use crate::provider::{Entry, Plain, Provider, Providers, agents_fix};
pub use crate::shed::{Agent, Launch, SHED_MIN_PROTOCOL, Shed, ShedError, Streamed, shed_fix};
pub use crate::store::{
    Kind, Member, Message, Queued, Reason, Role, RoomTurn, Store, StoreError, Thread,
};
pub use shed_client::Calls;
pub use shed_proto;

pub(crate) fn toml_text(v: &serde_json::Value) -> String {
    let mut out = String::new();
    toml_table(&mut out, "", v);
    out.trim_start().to_owned()
}

fn toml_table(out: &mut String, path: &str, v: &serde_json::Value) {
    use std::fmt::Write as _;

    use serde_json::Value as V;
    let bare = |k: &str| {
        !k.is_empty()
            && k.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    let key = |k: &str| {
        if bare(k) {
            k.to_owned()
        } else {
            V::from(k).to_string()
        }
    };
    let nested = |v: &V| {
        v.is_object()
            || v.as_array()
                .is_some_and(|a| a.first().is_some_and(V::is_object))
    };
    let Some(m) = v.as_object() else { return };
    for (k, v) in m {
        // `false` and `[]` are kept: a default may be `true` or "all" (`consolidate.on`, `tools`).
        let empty = v.is_null() || v.as_str() == Some("");
        if !empty && !nested(v) {
            writeln!(out, "{} = {v}", key(k)).ok();
        }
    }
    for (k, v) in m.iter().filter(|(_, v)| nested(v)) {
        let path = format!("{path}{}", key(k));
        let (items, open, close) = match v {
            V::Array(items) => (items.iter().collect(), "[[", "]]"),
            v if v.as_object().is_some_and(|o| !o.is_empty()) => (vec![v], "[", "]"),
            _ => (Vec::new(), "", ""),
        };
        for item in items {
            writeln!(out, "\n{open}{path}{close}").ok();
            toml_table(out, &format!("{path}."), item);
        }
    }
}

#[cfg(test)]
mod tests {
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
        let text = super::toml_text(&serde_json::to_value(&a).unwrap());
        let back: Agent = toml::from_str(&text).unwrap();
        assert!(!back.consolidate.unwrap().on, "{text}");
        assert_eq!(back.mcp[0].tools, Some(Vec::new()), "{text}");
    }

    #[test]
    fn a_legacy_blocks_key_reads_as_cards_and_saves_as_cards() {
        let a: Agent = toml::from_str("name = \"Ada\"\nblocks = \"none\"\n").unwrap();
        assert_eq!(a.cards.as_deref(), Some("none"));
        let text = super::toml_text(&serde_json::to_value(&a).unwrap());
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
}
