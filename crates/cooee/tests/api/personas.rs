use std::fs;

use cooee_core::{
    agents::{Agent, Style, route::WhoCanMessage},
    api::{AgentRow, ModelList, PersonaPanel, Said, Teach},
    mcp::Pick,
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

const LIMITED: &str = r#"name = "Ada"
agent = "fake-acp"
account = "home"
style = "detailed"
who_can_message = "none"

[[mcp]]
server = "gmail"
account = "main"
tools = ["search"]
"#;

fn limited(cooee: &Cooee) -> Agent {
    let home = cooee.config.parent().unwrap().join("agents/ada");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("agent.toml"), LIMITED).unwrap();
    fs::write(home.join("INSTRUCTIONS.md"), "").unwrap();
    cooee.typed("/personas/ada")
}

#[test]
fn a_persona_save_takes_the_new_account_and_keeps_who_may_ask_its_style_and_tool_limits() {
    let (cooee, _shed) = served("api-persona-kept", "");
    let was = limited(&cooee);
    assert_eq!(
        (was.style, was.who_can_message),
        (Style::Detailed, WhoCanMessage::Nobody)
    );
    let put = |account: Option<&str>| {
        let now: Agent = cooee.typed("/personas/ada");
        let edit = Agent {
            account: account.map(str::to_owned),
            mcp: Vec::new(),
            ..now
        };
        let r = cooee.send("PUT", "/personas/ada", &[], &edit);
        assert_eq!(r.status, 200, "{}", r.text());
        let saved: Agent = cooee.typed("/personas/ada");
        assert_eq!(
            (saved.style, saved.who_can_message, &saved.mcp),
            (was.style, was.who_can_message, &was.mcp)
        );
        saved.account
    };
    assert_eq!(put(Some("work")).as_deref(), Some("work"));
    assert_eq!(put(None).as_deref(), Some("work"), "left out: kept");
    assert_eq!(put(Some("")), None, "empty: cleared");
}

#[test]
fn a_connector_save_never_widens_a_picks_tools() {
    let (cooee, _shed) = served("api-picks-kept", "");
    let was = limited(&cooee);
    let picks = json!([{ "server": "gmail", "account": "main" }]);
    let r = cooee.send("PUT", "/personas/ada/connectors", &[], &picks);
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.typed::<Agent>().mcp, was.mcp);
    let saved: Agent = cooee.typed("/personas/ada");
    let limit = Pick {
        server: "gmail".to_owned(),
        account: Some("main".to_owned()),
        tools: Some(vec!["search".to_owned()]),
    };
    assert_eq!(saved.mcp, [limit]);
    assert_eq!(
        (saved.account, saved.style, saved.who_can_message),
        (was.account, was.style, was.who_can_message)
    );
}
