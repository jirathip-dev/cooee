use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Router, extract::State};
use cooee_ffi::client::ChatMove;
use cooee_ffi::models::ConnectorPick;
use cooee_proto::agents::{Agent, Style, route::WhoCanMessage};
use cooee_proto::api::codec;
use cooee_proto::mcp::Pick;

use crate::common::{client, serve};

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

fn answer(a: &Agent) -> Response {
    let body = codec::encode(a).unwrap();
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body).into_response()
}

async fn read(State(held): State<Held>) -> Response {
    answer(&held.lock().unwrap())
}

async fn save(State(held): State<Held>, body: Bytes) -> Response {
    let mut now = held.lock().unwrap();
    *now = codec::decode(&body).unwrap();
    answer(&now)
}

async fn pick(State(held): State<Held>, body: Bytes) -> Response {
    let mut now = held.lock().unwrap();
    now.mcp = codec::decode(&body).unwrap();
    answer(&now)
}

async fn fake() -> (String, Held) {
    let held = Held::new(Mutex::new(ada()));
    let app = Router::new()
        .route("/api/v1/personas/ada", get(read).put(save))
        .route("/api/v1/personas/ada/connectors", put(pick))
        .with_state(Arc::clone(&held));
    (serve(app).await, held)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_persona_draft_sends_back_every_field_it_was_read_with() {
    let (url, held) = fake().await;
    let c = client(&url, Some("tok"));
    let mut draft = c.persona("ada".into()).await.unwrap();
    draft.account = Some("work".into());
    let saved = c.save_persona(draft.clone()).await.unwrap();
    assert_eq!(saved, draft);
    let want = Agent {
        account: Some("work".into()),
        ..ada()
    };
    assert_eq!(*held.lock().unwrap(), want);
    draft.account = None;
    c.save_persona(draft).await.unwrap();
    let sent = held.lock().unwrap().account.clone();
    assert_eq!(sent.as_deref(), Some(""), "no account is sent as cleared");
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
