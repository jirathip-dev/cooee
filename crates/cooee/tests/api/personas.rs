use std::fs;

use cooee_core::{
    agents::{Agent, Role, Style, route::WhoCanMessage},
    api::{AgentRow, ModelList, PersonaPanel, Said, Teach},
    mcp::Pick,
    memory::Note,
};
use serde_json::json;

use crate::{served, support::Cooee};

pub(super) fn ada(cooee: &Cooee) -> Agent {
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
fn a_bot_is_made_whole_and_a_name_with_no_latin_letters_gets_an_id() {
    let (cooee, _shed) = served("api-persona-new", "");
    let new = |name: &str| json!({ "name": name, "agent": "fake-acp", "avatar": "bird-wren-2", "character": "Finds quiet places.", "model": "tiny", "effort": "high" });
    let made: Agent = cooee.post("/personas", &new("Scout"));
    let read: Agent = cooee.typed("/personas/scout");
    assert_eq!(read, made);
    assert_eq!(read.avatar.as_deref(), Some("bird-wren-2"));
    assert_eq!(
        (read.model.as_str(), read.effort.as_str()),
        ("tiny", "high")
    );
    let ids = ["นกแก้ว", "กา"].map(|name| {
        let made: Agent = cooee.post("/personas", &new(name));
        assert_eq!(made.name, name);
        made.id
    });
    assert!(ids.iter().all(|id| id.starts_with("bot-")), "{ids:?}");
    assert_ne!(ids[0], ids[1]);
    let blank = cooee.send("POST", "/personas", &[], &new("  "));
    assert_eq!(blank.status, 400, "{}", blank.text());
}

pub(super) fn chief(cooee: &Cooee) {
    let dir = cooee.config.with_file_name("agents").join("chief");
    fs::create_dir_all(&dir).unwrap();
    let toml = "name = \"Chief\"\nrole = \"chief\"\nagent = \"fake-acp\"\n";
    fs::write(dir.join("agent.toml"), toml).unwrap();
}

#[test]
fn chief_is_edited_and_stays_chief() {
    let (cooee, _shed) = served("api-persona-chief", "");
    chief(&cooee);
    let was: Agent = cooee.typed("/personas/chief");
    let edit = Agent {
        name: "Boss".to_owned(),
        avatar: Some("bird-galah-3".to_owned()),
        role: Role::Plain,
        ..was.clone()
    };
    let r = cooee.send("PUT", "/personas/chief", &[], &edit);
    assert_eq!(r.status, 200, "{}", r.text());
    let now: Agent = cooee.typed("/personas/chief");
    assert_eq!((now.name.as_str(), now.role), ("Boss", Role::Chief));
    assert_eq!(now.instructions, was.instructions);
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

#[test]
fn a_connector_save_with_an_unknown_key_is_refused_and_changes_nothing() {
    let (cooee, _shed) = served("api-picks-strict", "");
    let was = limited(&cooee);
    let picks = json!([
        { "server": "gmail", "account": "main" },
        { "server": "github", "tool": ["read"] }
    ]);
    let r = cooee.send("PUT", "/personas/ada/connectors", &[], &picks);
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(
        r.text().contains("unknown field `[1].tool`"),
        "{}",
        r.text()
    );
    let now: Agent = cooee.typed("/personas/ada");
    assert_eq!((now.mcp, now.version), (was.mcp, was.version));
}

#[test]
fn a_bot_with_a_newer_key_is_served_with_the_key_named() {
    let (cooee, _shed) = served("api-persona-newer", "");
    let dir = cooee.config.with_file_name("agents").join("kai");
    fs::create_dir_all(&dir).unwrap();
    let toml = "name = \"Kai\"\nagent = \"fake-acp\"\nfuse = 3\n";
    fs::write(dir.join("agent.toml"), toml).unwrap();
    let kai: Agent = cooee.typed("/personas/kai");
    assert_eq!(
        (kai.name.as_str(), kai.unknown),
        ("Kai", vec!["fuse".to_owned()])
    );
}
