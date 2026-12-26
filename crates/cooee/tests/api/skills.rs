use std::path::Path;

use cooee_core::api::{Created, PersonaPanel, SkillDraft, SkillEntry};
use serde_json::json;

use super::persona_rules::persona;
use crate::{
    served,
    support::{Cooee, FakeShed},
    threads::{chat, eventually, item, yours},
};

fn skill(name: &str, description: &str) -> SkillDraft {
    SkillDraft {
        name: name.to_owned(),
        description: description.to_owned(),
        body: "Do the thing.".to_owned(),
    }
}

#[test]
fn a_skill_is_added_read_renamed_and_removed() {
    let (cooee, _shed) = served("api-skills", "");
    let home = persona(&cooee, "scout", "");
    let saved: SkillDraft =
        cooee.post("/personas/scout/skills", &skill("meal-plan", "Plan meals."));
    assert_eq!(saved, skill("meal-plan", "Plan meals."));
    assert!(Path::new(&home.join("skills/meal-plan/SKILL.md")).exists());
    let list: Vec<SkillEntry> = cooee.typed("/personas/scout/skills");
    let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"meal-plan"), "{names:?}");
    let read: SkillDraft = cooee.typed("/personas/scout/skills/meal-plan");
    assert_eq!(read.body.trim(), "Do the thing.");
    let put = cooee.send(
        "PUT",
        "/personas/scout/skills/meal-plan",
        &[],
        &skill("menus", "Menus."),
    );
    assert_eq!(put.status, 200, "{}", put.text());
    assert_eq!(
        cooee.get("/personas/scout/skills/meal-plan").status,
        400,
        "renamed"
    );
    let r = cooee.send(
        "POST",
        "/personas/scout/skills",
        &[],
        &skill("Bad Name", "x"),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    let r = cooee.send("POST", "/personas/scout/skills", &[], &skill("two", "a\nb"));
    assert_eq!(r.status, 400, "{}", r.text());
    let gone = cooee.send("DELETE", "/personas/scout/skills/menus", &[], &json!(null));
    assert_eq!(gone.status, 200, "{}", gone.text());
    assert_eq!(cooee.get("/personas/scout/skills/menus").status, 400);
    let r = cooee.send(
        "POST",
        "/personas/scout/skill-link",
        &[],
        &json!({ "link": "not a link" }),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    let r = cooee.send("POST", "/threads/nope/skills/update", &[], &json!(null));
    assert_eq!(r.status, 404, "{}", r.text());
}

#[test]
fn a_refused_skill_says_why_in_words_and_changes_nothing() {
    let (cooee, _shed) = served("api-skills-refused", "");
    persona(&cooee, "scout", "");
    let packing: SkillDraft = cooee.post("/personas/scout/skills", &skill("packing", "Trips."));
    let _: SkillDraft = cooee.post("/personas/scout/skills", &skill("bills", "Bills."));
    let path = "/personas/scout/skills/packing";
    let refused = |name: &str, description: &str, why: &str| {
        let r = cooee.send("PUT", path, &[], &skill(name, description));
        assert_eq!(r.status, 400, "{}", r.text());
        assert!(r.text().contains(why), "{}", r.text());
    };
    refused("packing", "", "Say when to use it.");
    refused(
        "packing",
        &"x".repeat(121),
        "at most 120 characters, and this is 121.",
    );
    refused("bills", "Trips.", "There is a skill “Bills” already.");
    refused("", "Trips.", "Give it a name.");
    refused("café", "Trips.", "“café” can’t be a skill’s name");
    assert_eq!(cooee.typed::<SkillDraft>(path), packing);
    let r = cooee.send("DELETE", "/personas/scout/skills/gone", &[], &json!(null));
    let why = "There is no skill “Gone” any more.";
    assert!(r.status == 400 && r.text().contains(why), "{}", r.text());
}

fn last(shed: &FakeShed, id: &str) -> String {
    let prompt = shed.prompts(id).pop().unwrap();
    prompt.get("text").unwrap().to_string()
}

fn told(cooee: &Cooee, shed: &FakeShed, id: &str, text: &str) -> String {
    let before = shed.prompts(id).len();
    let sent = json!({ "text": text, "random_id": text });
    let _: serde_json::Value = cooee.post(&format!("/threads/{id}/send"), &sent);
    eventually(|| shed.prompts(id).len() == before + 1);
    let prompt = last(shed, id);
    shed.reply(id, "ok");
    item(cooee, id, |i| yours(i, text));
    prompt
}

#[test]
fn a_new_changed_or_removed_skill_reaches_the_bots_next_turn_once() {
    let (cooee, shed) = chat("api-skills-turn");
    persona(&cooee, "scout", "");
    let start =
        json!({ "agent": "fake-acp", "text": "hello", "random_id": "b1", "profile": "scout" });
    let id = cooee.post::<_, Created>("/threads", &start).id;
    shed.reply(&id, "hi");
    let tell = |text: &str| told(&cooee, &shed, &id, text);
    assert!(!tell("anything new?").contains("skills"));

    let panel: PersonaPanel = cooee.post("/personas/scout/library", &json!({ "name": "packing" }));
    assert_eq!(panel.skills.len(), 1);
    let added = tell("pack for me");
    assert!(added.contains("- packing: Make a packing list"), "{added}");
    assert!(added.contains("pack for me"), "{added}");
    assert!(!tell("thanks").contains("skill"));

    let path = "/personas/scout/skills/packing";
    let mut changed: SkillDraft = cooee.typed(path);
    changed.body.push_str("\nAlways pack a hat.");
    let r = cooee.send("PUT", path, &[], &changed);
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(!tell("/compact").contains("skill"), "a command stays one");
    let edited = tell("pack again");
    assert!(
        edited.contains("read it again before you use it"),
        "{edited}"
    );
    assert!(!tell("nice").contains("skill"));

    let r = cooee.send("DELETE", path, &[], &json!(null));
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(tell("and now?").contains("you have none now"));
    assert!(!tell("bye").contains("skill"));
}

#[test]
fn a_chat_that_starts_after_a_skill_was_added_is_told_of_it_only_once() {
    let (cooee, shed) = chat("api-skills-start");
    persona(&cooee, "scout", "");
    let _: SkillDraft = cooee.post("/personas/scout/skills", &skill("packing", "For trips."));
    let start =
        json!({ "agent": "fake-acp", "text": "hello", "random_id": "b1", "profile": "scout" });
    let id = cooee.post::<_, Created>("/threads", &start).id;
    let first = last(&shed, &id);
    assert_eq!(first.matches("- packing: For trips.").count(), 1, "{first}");
    shed.reply(&id, "hi");
    assert!(!told(&cooee, &shed, &id, "pack").contains("skill"));
}
