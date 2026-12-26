use std::fs;

use cooee_core::{
    api::{AsksMode, Empty, RuleRow},
    rules::Asks,
};
use serde_json::json;

use crate::{served, support::Cooee};

pub fn persona(cooee: &Cooee, id: &str, extra: &str) -> std::path::PathBuf {
    let dir = cooee.config.parent().unwrap();
    let folder = dir.join("root/project");
    let home = dir.join("agents").join(id);
    fs::create_dir_all(&home).unwrap();
    let toml = format!(
        "name = \"Scout\"\nagent = \"fake-acp\"\nfolder = {:?}\n{extra}",
        folder.display().to_string()
    );
    fs::write(home.join("agent.toml"), toml).unwrap();
    fs::write(home.join("INSTRUCTIONS.md"), "").unwrap();
    home
}

fn rules(cooee: &Cooee) -> Vec<RuleRow> {
    cooee.typed("/personas/scout/rules")
}

#[test]
fn a_new_persona_has_removable_starter_rules_and_a_settings_rule_reads_in_plain_words() {
    let (cooee, _shed) = served("api-rules", "");
    let home = persona(&cooee, "scout", "");
    let starter = rules(&cooee);
    assert_eq!(starter.len(), 2, "{starter:?}");
    assert!(
        starter[0].words.starts_with("Allow reading any file in"),
        "{:?}",
        starter[0]
    );
    let search = starter[1].rule.id.clone();
    let gone = format!("/personas/scout/rules/{search}");
    let _: Empty = cooee.send("DELETE", &gone, &[], &json!(null)).typed();
    assert_eq!(rules(&cooee).len(), 1);
    assert_eq!(
        cooee.send("DELETE", &gone, &[], &json!(null)).status,
        400,
        "gone once"
    );
    let row: RuleRow = cooee.post(
        "/personas/scout/rules",
        &json!({ "effect": "deny", "kind": "run", "pattern": "cargo publish*" }),
    );
    assert_eq!(
        (row.rule.by.as_str(), row.rule.pattern.as_str()),
        ("settings", "cargo publish*")
    );
    assert!(row.rule.at > 0 && !row.words.is_empty());
    assert_eq!(rules(&cooee).last().unwrap().rule.id, row.rule.id);
    let home_dir = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap();
    let tilde: RuleRow = cooee.post(
        "/personas/scout/rules",
        &json!({
            "effect": "allow",
            "kind": "read",
            "pattern": "**",
            "folder": "~/workspace/project"
        }),
    );
    assert_eq!(
        tilde.rule.folder.as_deref(),
        Some(home_dir.join("workspace/project").as_path()),
        "`~` expands against the host's `$HOME`"
    );
    let rel =
        json!({ "effect": "allow", "kind": "read", "pattern": "**", "folder": "relative/path" });
    let r = cooee.send("POST", "/personas/scout/rules", &[], &rel);
    assert_eq!(r.status, 400, "{}", r.text());
    let bad_user =
        json!({ "effect": "allow", "kind": "read", "pattern": "**", "folder": "~other/path" });
    let r = cooee.send("POST", "/personas/scout/rules", &[], &bad_user);
    assert_eq!(r.status, 400, "{}", r.text());
    let bad = json!({ "effect": "maybe", "kind": "run", "pattern": "x" });
    let r = cooee.send("POST", "/personas/scout/rules", &[], &bad);
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(home.join("rules.toml").exists());
    assert_eq!(cooee.get("/personas/nobody/rules").status, 400);
}

#[test]
fn the_ask_mode_reads_the_personas_policy_and_saves_to_its_rules_file() {
    let (cooee, _shed) = served("api-asks", "");
    let home = persona(&cooee, "scout", "");
    let mode: AsksMode = cooee.typed("/personas/scout/asks");
    assert_eq!(
        mode.asks,
        Asks::default(),
        "a new persona asks only for risky actions"
    );
    let set = cooee.send(
        "PUT",
        "/personas/scout/asks",
        &[],
        &json!({ "asks": "all" }),
    );
    assert_eq!(set.status, 200, "{}", set.text());
    let all: AsksMode = set.typed();
    assert_eq!(cooee.typed::<AsksMode>("/personas/scout/asks"), all);
    let text = fs::read_to_string(home.join("rules.toml")).unwrap();
    assert!(text.contains("asks = \"all\""), "{text}");
    let bad = cooee.send(
        "PUT",
        "/personas/scout/asks",
        &[],
        &json!({ "asks": "sometimes" }),
    );
    assert_eq!(bad.status, 400, "{}", bad.text());
    for (policy, asks) in [("ask", "all"), ("allow", "skip")] {
        persona(&cooee, policy, &format!("policy = \"{policy}\"\n"));
        let mode: AsksMode = cooee.typed(&format!("/personas/{policy}/asks"));
        assert_eq!(
            serde_json::to_value(mode.asks).unwrap(),
            json!(asks),
            "{policy}"
        );
    }
}
