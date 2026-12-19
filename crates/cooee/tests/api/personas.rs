//! The personas, their memory, the owner's facts, the agents and models, and the persona panel.

use cooee_core::{
    agents::Agent,
    api::{AgentRow, ModelList, PersonaPanel, Said, Teach},
    memory::Note,
};
use serde_json::json;

use crate::{served, support::Cooee};

fn ada(cooee: &Cooee) -> Agent {
    cooee.post("/personas", &json!({ "name": "Ada", "agent": "fake-acp" }))
}

#[test]
fn a_persona_is_made_read_changed_and_deleted() {
    let (cooee, _shed) = served("api-personas", "");
    let made = ada(&cooee);
    assert_eq!((made.id.as_str(), made.name.as_str()), ("ada", "Ada"));
    let all: Vec<Agent> = cooee.typed("/personas");
    assert!(all.iter().any(|p| p.id == "ada"), "{all:?}");
    let one: Agent = cooee.typed("/personas/ada");
    assert_eq!(one.agent, "fake-acp");
    let changed = Agent {
        character: "Curious.".to_owned(),
        ..one
    };
    let r = cooee.send("PUT", "/personas/ada", &[], &changed);
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.typed::<Agent>().character, "Curious.");
    let again = cooee.send("POST", "/personas", &[], &json!({ "name": "Ada" }));
    assert_eq!(
        again.status,
        400,
        "a second Ada needs a name of its own: {}",
        again.text()
    );
    let r = cooee.send("DELETE", "/personas/ada", &[], &json!({}));
    assert_eq!(r.typed::<Said>().text, "deleted");
    assert_eq!(cooee.get("/personas/ada").status, 400);
}

#[test]
fn a_personas_memory_and_the_owners_facts_are_added_replaced_dropped_and_cleared() {
    let (cooee, _shed) = served("api-memory", "");
    ada(&cooee);
    let note: Option<Note> = cooee.post("/personas/ada/memory", &json!({ "text": "Likes tea." }));
    let note = note.expect("a note");
    let path = format!("/personas/ada/memory/{}", note.id);
    let r = cooee.send("PUT", &path, &[], &json!({ "text": "Likes green tea." }));
    assert_eq!(r.status, 200, "{}", r.text());
    let notes: Vec<Note> = cooee.typed("/personas/ada/memory");
    assert_eq!(
        notes.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(),
        ["Likes green tea."]
    );
    let id = notes[0].id.clone();
    let r = cooee.send(
        "DELETE",
        &format!("/personas/ada/memory/{id}"),
        &[],
        &json!({}),
    );
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(cooee.typed::<Vec<Note>>("/personas/ada/memory"), []);
    let _: Option<Note> = cooee.post("/owner/memory", &json!({ "text": "Lives in Sydney." }));
    let facts: Vec<Note> = cooee.typed("/owner/memory");
    assert_eq!(facts.len(), 1);
    let r = cooee.send("DELETE", "/owner/memory", &[], &json!({}));
    assert_eq!(r.typed::<Said>().text, "cleared");
    assert_eq!(cooee.typed::<Vec<Note>>("/owner/memory"), []);
}

#[test]
fn the_agents_are_shed_s_and_no_model_is_offered_yet() {
    let (cooee, _shed) = served("api-agents", "");
    let agents: Vec<AgentRow> = cooee.typed("/agents");
    let fake = agents
        .iter()
        .find(|a| a.id == "fake-acp")
        .expect("the fake shed's agent");
    assert_eq!(fake.provider, None, "no providers are configured: {fake:?}");
    assert_eq!(cooee.typed::<Vec<ModelList>>("/models"), []);
}

#[test]
fn the_panel_shows_the_persona_its_memory_and_what_a_chat_can_teach_it() {
    let (cooee, _shed) = served("api-panel", "");
    ada(&cooee);
    let _: Option<Note> = cooee.post("/personas/ada/memory", &json!({ "text": "Likes tea." }));
    let panel: PersonaPanel = cooee.typed("/personas/ada/panel");
    assert_eq!(panel.persona.id, "ada");
    assert_eq!(panel.notes.len(), 1);
    assert!(panel.routines.is_empty() && panel.skills.is_empty());
    let teach: Vec<&str> = panel.teach.iter().map(|t| t.action.as_str()).collect();
    assert_eq!(teach, ["skill", "routine"]);
    assert_eq!(cooee.typed::<Vec<Teach>>("/personas/ada/chat"), panel.teach);
    assert!(!panel.library.is_empty(), "the starter library");
}

#[test]
fn the_panels_actions_refuse_what_they_cannot_do() {
    let (cooee, _shed) = served("api-panel-acts", "");
    ada(&cooee);
    let bad = cooee.send(
        "POST",
        "/personas/ada/teach",
        &[],
        &json!({ "action": "x", "thread": "t" }),
    );
    assert_eq!(bad.status, 400, "{}", bad.text());
    let gone = json!({ "action": "skill", "thread": "nope" });
    assert_eq!(
        cooee.send("POST", "/personas/ada/teach", &[], &gone).status,
        404
    );
    let r = cooee.send(
        "POST",
        "/personas/ada/library",
        &[],
        &json!({ "name": "no such skill" }),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    let r = cooee.send(
        "PUT",
        "/personas/ada/connectors",
        &[],
        &json!([{ "server": "gmail" }]),
    );
    assert_eq!(r.status, 400);
    assert!(
        r.text().contains("there is no connector gmail"),
        "{}",
        r.text()
    );
    let picked = cooee.send("PUT", "/personas/ada/connectors", &[], &json!([]));
    assert_eq!(picked.status, 200, "{}", picked.text());
    assert_eq!(picked.typed::<Agent>().mcp, []);
    let r = cooee.send("POST", "/personas/ada/routines/nope/test", &[], &json!({}));
    assert_eq!(r.status, 400, "{}", r.text());
}
