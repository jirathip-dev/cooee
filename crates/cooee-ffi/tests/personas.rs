use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Router, extract::State};
use cooee_ffi::client::ChatMove;
use cooee_ffi::models::{BotDraft, ConnectorPick, pick_model};
use cooee_proto::BirdSpecies;
use cooee_proto::agents::{Agent, Style, route::WhoCanMessage};
use cooee_proto::api::{PersonaPanel, codec};
use cooee_proto::mcp::Pick;

use crate::common::{client, refused, serve};

type Held = Arc<Mutex<Agent>>;

fn ada() -> Agent {
    Agent {
        id: "ada".into(),
        name: "Ada".into(),
        agent: "codex".into(),
        style: Style::Detailed,
        who_can_message: WhoCanMessage::Nobody,
        account: Some("home".into()),
        mcp: vec![Pick {
            server: "gmail".into(),
            tools: Some(vec!["search".into()]),
            account: Some("main".into()),
        }],
        ..Agent::default()
    }
}

fn answer<T: serde::Serialize>(a: &T) -> Response {
    let body = codec::encode(a).unwrap();
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body).into_response()
}

async fn read(State(held): State<Held>) -> Response {
    answer(&*held.lock().unwrap())
}

async fn save(State(held): State<Held>, body: Bytes) -> Response {
    let mut now = held.lock().unwrap();
    *now = codec::decode(&body).unwrap();
    answer(&*now)
}

async fn pick(State(held): State<Held>, body: Bytes) -> Response {
    let mut now = held.lock().unwrap();
    now.mcp = codec::decode(&body).unwrap();
    answer(&*now)
}

fn json(body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body).into_response()
}

async fn panel(State(held): State<Held>) -> Response {
    let panel = PersonaPanel {
        persona: held.lock().unwrap().clone(),
        ..PersonaPanel::default()
    };
    answer(&panel)
}

async fn list(State(held): State<Held>) -> Response {
    answer(&vec![held.lock().unwrap().clone()])
}

async fn make(State(held): State<Held>, body: Bytes) -> Response {
    let sent: Agent = codec::decode(&body).unwrap();
    if sent.name == "Ada" {
        let why = "\"Ada\" needs a name of its own";
        return (StatusCode::BAD_REQUEST, [("cooee-error", "1")], why).into_response();
    }
    let mut now = held.lock().unwrap();
    *now = Agent {
        id: "new".into(),
        ..sent
    };
    answer(&*now)
}

const AGENTS: &str = r#"[{"id":"claude","name":"Claude","icon":null,"provider":"claude","efforts":["low","high"],"gaps":[],"sign_in":"ready"},
  {"id":"codex","name":"Codex","icon":null,"provider":"codex","efforts":[],"gaps":[],"sign_in":"ready"}]"#;

const MODELS: &str =
    r#"[{"agent":"claude","account":"","seen":10,"models":[["opus","Opus 5.5"]],"short":{}}]"#;

async fn fake() -> (String, Held) {
    let held = Held::new(Mutex::new(ada()));
    let app = Router::new()
        .route("/api/v1/personas/ada", get(read).put(save))
        .route("/api/v1/personas/ada/connectors", put(pick))
        .route("/api/v1/personas/ada/panel", get(panel))
        .route("/api/v1/personas", get(list).post(make))
        .route("/api/v1/agents", get(|| async { json(AGENTS) }))
        .route("/api/v1/models", get(|| async { json(MODELS) }))
        .with_state(Arc::clone(&held));
    (serve(app).await, held)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_saved_bot_keeps_what_the_sheet_does_not_show_and_what_changed_since() {
    let (url, held) = fake().await;
    let c = client(&url, Some("tok"));
    let sheet = c.bot_sheet(Some("ada".into())).await.unwrap();
    let now = BotDraft {
        avatar: Some("bird-wren-2".into()),
        about: " Counts engines. ".into(),
        ..sheet.draft.clone()
    };
    held.lock().unwrap().name = "Countess".into();
    let saved = c.save_bot(sheet.draft, now).await.unwrap();
    assert_eq!(saved.bird.species, BirdSpecies::Wren);
    let want = Agent {
        name: "Countess".into(),
        avatar: Some("bird-wren-2".into()),
        character: "Counts engines.".into(),
        ..ada()
    };
    assert_eq!(*held.lock().unwrap(), want);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picked_model_moves_the_bot_with_its_account() {
    let (url, held) = fake().await;
    let c = client(&url, Some("tok"));
    let sheet = c.bot_sheet(Some("ada".into())).await.unwrap();
    let claude = sheet.plans.iter().find(|p| p.agent == "claude").unwrap();
    let now = pick_model(sheet.draft.clone(), claude, "opus".into());
    c.save_bot(sheet.draft, now).await.unwrap();
    let want = Agent {
        agent: "claude".into(),
        model: "opus".into(),
        account: Some(String::new()),
        ..ada()
    };
    assert_eq!(*held.lock().unwrap(), want, "no account is sent as cleared");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_bot_is_posted_whole_and_a_refusal_says_why() {
    let (url, held) = fake().await;
    let c = client(&url, Some("tok"));
    let sheet = c.bot_sheet(None).await.unwrap();
    assert_eq!((sheet.draft.id.as_str(), sheet.removal), ("", None));
    let now = BotDraft {
        name: " Scout ".into(),
        about: "Finds quiet places.".into(),
        ..sheet.draft.clone()
    };
    let made = c.save_bot(sheet.draft.clone(), now.clone()).await.unwrap();
    assert_eq!((made.id.as_str(), made.name.as_str()), ("new", "Scout"));
    let sent = held.lock().unwrap().clone();
    assert_eq!(sent.character, "Finds quiet places.");
    assert_eq!(sent.avatar, now.avatar);
    assert_ne!(sent.agent, "");
    let taken = BotDraft {
        name: "Ada".into(),
        ..now
    };
    let e = c.save_bot(sheet.draft, taken).await.unwrap_err();
    assert_eq!(e, refused(400, "\"Ada\" needs a name of its own"));
}

#[tokio::test(flavor = "multi_thread")]
async fn connector_picks_keep_their_tool_limits() {
    let (url, held) = fake().await;
    let c = client(&url, Some("tok"));
    let mut picks = c.persona("ada".into()).await.unwrap().mcp;
    picks.push(ConnectorPick {
        server: "linear".into(),
        account: None,
        tools: None,
    });
    let saved = c
        .set_persona_connectors("ada".into(), picks.clone())
        .await
        .unwrap();
    assert_eq!(saved.mcp, picks);
    let sent = held.lock().unwrap().mcp.clone();
    assert_eq!(sent[0], ada().mcp[0]);
    assert_eq!(sent[1].tools, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_with_a_bot_pins_and_renames_the_bot_and_keeps_the_rest() {
    let (url, held) = fake().await;
    let c = client(&url, Some("tok"));
    let bot = || Some("ada".to_owned());
    let pin = ChatMove::Pin { on: true };
    c.move_chat("t1".into(), bot(), pin).await.unwrap();
    let name = "Countess".to_owned();
    c.move_chat("t1".into(), bot(), ChatMove::Rename { name })
        .await
        .unwrap();
    let want = Agent {
        name: "Countess".into(),
        pinned: true,
        ..ada()
    };
    assert_eq!(*held.lock().unwrap(), want);
}
