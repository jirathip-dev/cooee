#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use crate::common::{client, serve};
use axum::Router;
use axum::body::Bytes;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use cooee_ffi::FfiError;
use cooee_ffi::models::{ItemBody, Tone, ToolStatus};
use cooee_proto::api::{Approve, Message, ModelPick, QueuedRef, codec};
use cooee_proto::pairing::{Assertion, NewPasskey};

const HOME: &str = r#"{"threads":[{"id":"t1","title":"Q3","persona":"analyst","state":"blocked","last":"Allow?","unseen":1}],
  "personas":[{"id":"analyst","name":"Analyst","character":"","instructions":"","folder":"","agent":"codex","model":"","effort":"","unread":1}]}"#;
const PAGE: &str = r#"{"items":[{"id":1,"at":1,"kind":"tool","call":"c","title":"cargo test","action":"run","status":"completed"}],
  "skipped_before":0,"skipped_after":0,"turn":{"text":"","state":"working"},"cursor":"b.3","queue":[],"waiting":null}"#;
const GROUP: &str = r#"{"items":[],"skipped_before":0,"skipped_after":0,"turn":{"text":"","state":"blocked"},"cursor":"b.4","queue":[],"waiting":null,
  "taking":{"member":"analyst","reason":"round","doing":"Waiting for you"},
  "asks":[{"member":"analyst","session":"s1","item":{"id":4,"at":1,"kind":"approval","tool":"fetch sec.gov","options":[]}}]}"#;

fn json(body: &'static str) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body)
}

async fn send(body: Bytes) -> impl IntoResponse {
    let m: Message = codec::decode(&body).unwrap();
    let item = format!(
        r#"{{"id":2,"at":1,"kind":"you","text":"{}","random_id":"{}"}}"#,
        m.text, m.random_id.0
    );
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], item)
}

async fn unqueue(body: Bytes) -> impl IntoResponse {
    let q: QueuedRef = codec::decode(&body).unwrap();
    let left = format!(r#"[{{"text":"kept","random_id":"{}x"}}]"#, q.random_id);
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], left)
}

async fn pick_model(body: Bytes) -> impl IntoResponse {
    let p: ModelPick = codec::decode(&body).unwrap();
    let model = if p.model.is_empty() {
        "default"
    } else {
        p.model.as_str()
    };
    let effort = match p.effort.as_deref() {
        None => "kept",
        Some("") => "default",
        Some(e) => e,
    };
    let item = format!(
        r#"{{"id":3,"at":2,"kind":"note","text":"model {model} · effort {effort} from the next start"}}"#
    );
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], item)
}

async fn register(body: Bytes) -> impl IntoResponse {
    let key: NewPasskey = codec::decode(&body).unwrap();
    assert_eq!(key.id, "k1");
    json(r#"{"text":"passkey saved"}"#)
}

async fn approve(body: Bytes) -> impl IntoResponse {
    let a: Approve = codec::decode(&body).unwrap();
    if a.option == "approve" {
        let Some(p) = a.passkey else {
            return (
                StatusCode::FORBIDDEN,
                [("cooee-error", "1")],
                "Approving this needs Face ID.",
            )
                .into_response();
        };
        assert_eq!((a.item, p.id.as_str(), p.sig.as_str()), (4, "k1", "sig1"));
    }
    json("null").into_response()
}

async fn fake() -> String {
    let app = Router::new()
        .route("/api/v1/home", get(|| async { json(HOME) }))
        .route("/api/v1/threads/t1/messages", get(|| async { json(PAGE) }))
        .route("/api/v1/threads/g1/messages", get(|| async { json(GROUP) }))
        .route("/api/v1/threads/t1/send", post(send))
        .route("/api/v1/threads/t1/unqueue", post(unqueue))
        .route("/api/v1/threads/t1/model", post(pick_model))
        .route("/api/v1/threads/t1/cancel", post(|| async { json("null") }))
        .route(
            "/api/v1/passkey/challenge",
            post(|| async { json(r#"{"challenge":"c1","ids":[]}"#) }),
        )
        .route("/api/v1/passkeys", post(register))
        .route("/api/v1/threads/t1/approve", post(approve));
    serve(app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_a_page_a_send_a_queue_and_a_stop() {
    let c = client(&fake().await, Some("tok"));
    let s = c.sessions().await.unwrap();
    assert_eq!(
        (s.rows[0].title.as_str(), s.rows[0].tone),
        ("Analyst", Tone::Needs)
    );
    assert_eq!(s.pinned[0].unread, 1);
    let page = c.page("t1".into(), None, 50).await.unwrap();
    assert_eq!(page.cursor, "b.3");
    assert_eq!((page.asks.len(), page.taking), (0, None));
    let group = c.page("g1".into(), None, 50).await.unwrap();
    let ask = &group.asks[0];
    assert_eq!(
        (ask.member.as_str(), ask.session.as_str()),
        ("analyst", "s1")
    );
    assert_eq!(group.taking.unwrap().doing, "Waiting for you");
    assert!(matches!(
        page.items[0].body,
        ItemBody::Tool {
            status: ToolStatus::Done,
            ..
        }
    ));
    let sent = c
        .send("t1".into(), "hi".into(), "r1".into(), vec![])
        .await
        .unwrap();
    assert_eq!(sent.text.as_deref(), Some("hi"));
    let left = c.unqueue("t1".into(), "r2".into()).await.unwrap();
    assert_eq!(left[0].random_id, "r2x");
    let picked = c
        .pick_model("t1".into(), "gpt-5.5".into(), Some(String::new()))
        .await
        .unwrap();
    assert!(matches!(
        picked.body,
        ItemBody::Note { ref text } if text == "model gpt-5.5 · effort default from the next start"
    ));
    let kept = c
        .pick_model("t1".into(), "gpt-5.5".into(), None)
        .await
        .unwrap();
    assert!(matches!(
        kept.body,
        ItemBody::Note { ref text } if text == "model gpt-5.5 · effort kept from the next start"
    ));
    assert!(
        c.pick_model("../x".into(), "gpt-5.5".into(), None)
            .await
            .is_err()
    );
    c.stop("t1".into()).await.unwrap();
    assert!(c.stop("../x".into()).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn face_id_answer_sends_passkey_assertion_and_missing_proof_is_refused() {
    let c = client(&fake().await, Some("tok"));
    let asked = c.passkey_challenge().await.unwrap();
    assert_eq!(
        (asked.challenge.as_str(), asked.ids.is_empty()),
        ("c1", true)
    );
    c.register_passkey(NewPasskey {
        id: "k1".into(),
        key: "spki".into(),
        client: "c".into(),
        auth: "a".into(),
    })
    .await
    .unwrap();
    let refused = c
        .answer("t1".into(), 4, "approve".into(), None, None)
        .await
        .unwrap_err();
    assert!(matches!(refused, FfiError::Http { status: 403, .. }));
    let proof = Assertion {
        id: "k1".into(),
        client: "c".into(),
        auth: "a".into(),
        sig: "sig1".into(),
    };
    c.answer("t1".into(), 4, "approve".into(), None, Some(proof))
        .await
        .unwrap();
}
