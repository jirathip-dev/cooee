//! Roundtrip FFI tests for Wave 7 typed calls: Persona Panel, Agent Picker, Rules, Sign-ins, Devices, Connectors
//! and Shed Terminal (including live SSE screen watch).
#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use cooee_ffi::FfiError;
use cooee_ffi::client::TerminalListener;
use cooee_ffi::models::{AsksModeKind, NewRuleInput, RuleEffectKind, TerminalUpdateInfo};
use cooee_proto::action::Kind;
use cooee_proto::api::codec;

use crate::common::{client, serve};

fn json(body: &'static str) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body)
}

const PANEL: &str = r#"{"persona":{"id":"analyst","name":"Analyst","role":"","style":"chat","character":"Careful","instructions":"Cite sources","folder":"~/work","agent":"codex","model":"gpt-5.5","effort":""},
  "routines":[{"id":"r1","name":"Nightly e2e","when":"Daily 02:00","on":true,"next":"ran 2h ago"}],
  "notes":[{"id":"n1","text":"Prefers concise tables","by":"owner","at":1700000000000}],
  "skills":[{"name":"filing-check","description":"Check 10-Q tables"}],
  "library":[{"name":"release-notes","description":"Draft release notes"}],
  "teach":[{"label":"Save as skill","action":"skill"}]}"#;

const AGENTS: &str = r#"[{"id":"claude","name":"Claude","icon":null,"provider":"claude","efforts":["low","high"],"gaps":[],"sign_in":"ready"},
  {"id":"codex","name":"Codex","icon":null,"provider":"codex","efforts":[],"gaps":[{"kind":"run","words":"Codex never asks before running commands in its sandbox."}],"sign_in":"ready"}]"#;

const MODELS: &str =
    r#"[{"agent":"codex","account":"","seen":10,"models":[["gpt-5.5","GPT-5.5"]],"short":{}}]"#;

const RULES: &str = r#"[{"id":"rl1","effect":"allow","kind":"run","pattern":"cargo test*","folder":"~/work","by":"settings","at":1700000000000,"words":"Allow running cargo test* in ~/work"}]"#;

const SIGNINS: &str = r#"[{"id":"claude/default","title":"claude · main login","state":"ready","resets_at":null,"hot":null,"account":{"provider":"claude","name":"default","usage":{"windows":[{"id":"session","used_pct":34,"resets_at":null}],"read_at":1700000000}}}]"#;

const DEVICES: &str =
    r#"[{"id":"d1","label":"Mac","created":1700000000000,"used":1700000000000,"me":true}]"#;

const CONNECTORS: &str = r#"{"catalogue":[{"name":"notion","label":"Notion","publisher":"Notion","source":"catalogue","reviewed":true,"host":"mcp.notion.com","leaves":"Reads pages you name.","checked":"2026-11-20","auth":"oauth","enabled":false,"accounts":[],"tools":{"read":["search"],"write":["create_page"],"never":[]}}],
  "connectors":[{"name":"linear","label":"Linear","publisher":"Linear","source":"catalogue","reviewed":true,"host":"mcp.linear.app","leaves":"Reads and updates issues.","checked":"2026-11-20","auth":"oauth","enabled":true,"accounts":[{"name":"main","state":"signed_in","why":null,"scopes":[],"since":1700000000000,"personas":["Analyst"]}],"tools":{"read":["list_issues"],"write":["create_issue"],"never":[]}}]}"#;

const SHELLS: &str = r#"[{"name":"owner-1","owner":true,"cmd":"/bin/zsh -l","state":null},{"name":"cooee-a","owner":false,"cmd":"claude-acp","state":"working"}]"#;

const TERM_SSE: &str = "event: screen\ndata: {\"full\":true,\"rows\":2,\"cols\":80,\"cursor_row\":0,\"cursor_col\":2,\"lines\":[{\"row\":0,\"text\":\"$ \"}]}\n\nevent: closed\ndata: {}\n\n";
const TERM_LOCKED_SSE: &str = "event: locked\ndata: {}\n\n";

struct Recorder {
    updates: Mutex<Vec<TerminalUpdateInfo>>,
    error: Mutex<Option<FfiError>>,
    done: tokio::sync::Notify,
}

impl TerminalListener for Recorder {
    fn on_update(&self, update: TerminalUpdateInfo) {
        self.updates.lock().unwrap().push(update);
    }
    fn on_closed(&self, error: Option<FfiError>) {
        *self.error.lock().unwrap() = error;
        self.done.notify_one();
    }
}

async fn fake() -> String {
    let app = Router::new()
        .route("/api/v1/personas/analyst/panel", get(|| async { json(PANEL) }))
        .route("/api/v1/agents", get(|| async { json(AGENTS) }))
        .route("/api/v1/models", get(|| async { json(MODELS) }))
        .route(
            "/api/v1/personas/analyst/rules",
            get(|| async { json(RULES) }).post(|| async {
                json(r#"{"id":"rl2","effect":"deny","kind":"fetch","pattern":"evil.test","folder":null,"by":"settings","at":2,"words":"Deny fetching evil.test"}"#)
            }),
        )
        .route("/api/v1/personas/analyst/rules/rl1", delete(|| async { json("{}") }))
        .route(
            "/api/v1/personas/analyst/asks",
            get(|| async { json(r#"{"asks":"risky"}"#) })
                .put(|| async { json(r#"{"asks":"all"}"#) }),
        )
        .route("/api/v1/signins", get(|| async { json(SIGNINS) }))
        .route("/api/v1/devices", get(|| async { json(DEVICES) }))
        .route("/api/v1/pair/asks", get(|| async { json("[]") }))
        .route("/api/v1/passkeys", get(|| async { json("[]") }))
        .route("/api/v1/connectors", get(|| async { json(CONNECTORS) }))
        .route("/api/v1/terminals", get(|| async { json(SHELLS) }))
        .route("/api/v1/terminals/unlock", post(|| async { json(r#"{"text":"unlocked"}"#) }))
        .route("/api/v1/terminals/shell", post(|| async { json(r#"{"terminal":"owner-2"}"#) }))
        .route("/api/v1/terminals/owner-1/input", post(|| async { json("{}") }))
        .route("/api/v1/terminals/owner-1/keys", post(|| async { json("{}") }))
        .route(
            "/api/v1/terminals/owner-1/watch",
            get(|| async { ([(header::CONTENT_TYPE, "text/event-stream")], TERM_SSE) }),
        )
        .route(
            "/api/v1/terminals/owner-locked/watch",
            get(|| async { ([(header::CONTENT_TYPE, "text/event-stream")], TERM_LOCKED_SSE) }),
        );
    serve(app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn panels_and_rules_roundtrip() {
    let c = client(&fake().await, Some("tok"));

    let panel = c.persona_panel("analyst".into()).await.unwrap();
    assert_eq!(panel.persona.name, "Analyst");
    assert_eq!(panel.routines[0].name, "Nightly e2e");
    assert_eq!(panel.notes[0].text, "Prefers concise tables");

    let agents = c.agents().await.unwrap();
    assert_eq!(agents.len(), 2);
    assert_eq!(agents[1].gaps[0].kind, Some(Kind::Run));
    let models = c.models().await.unwrap();
    assert_eq!(models[0].models[0].name, "GPT-5.5");

    let rules = c.rules("analyst".into()).await.unwrap();
    assert_eq!(rules[0].effect, RuleEffectKind::Allow);
    let added = c
        .add_rule(
            "analyst".into(),
            NewRuleInput {
                effect: RuleEffectKind::Deny,
                kind: Kind::Fetch,
                pattern: "evil.test".into(),
                folder: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(added.id, "rl2");
    c.remove_rule("analyst".into(), "rl1".into()).await.unwrap();
    assert_eq!(
        c.asks_mode("analyst".into()).await.unwrap(),
        AsksModeKind::Risky
    );
    assert_eq!(
        c.set_asks_mode("analyst".into(), AsksModeKind::All)
            .await
            .unwrap(),
        AsksModeKind::All
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_connectors_and_terminal_roundtrip() {
    let c = client(&fake().await, Some("tok"));

    let signins = c.signins().await.unwrap();
    assert_eq!(signins[0].windows[0].id, "session");
    let devices = c.devices().await.unwrap();
    assert!(devices[0].me);
    let connectors = c.connectors().await.unwrap();
    assert_eq!(connectors.connectors[0].label, "Linear");
    assert_eq!(connectors.catalogue[0].label, "Notion");

    c.unlock_terminal(cooee_proto::pairing::Assertion {
        id: "k1".into(),
        client: "c".into(),
        auth: "a".into(),
        sig: "s".into(),
    })
    .await
    .unwrap();
    let shells = c.terminals().await.unwrap();
    assert_eq!(
        (shells[0].name.as_str(), shells[0].owner),
        ("owner-1", true)
    );
    assert_eq!(c.new_shell().await.unwrap(), "owner-2");
    c.terminal_input("owner-1".into(), "ls\n".into())
        .await
        .unwrap();
    c.terminal_keys("owner-1".into(), vec!["enter".into()])
        .await
        .unwrap();

    let rec = Arc::new(Recorder {
        updates: Mutex::new(Vec::new()),
        error: Mutex::new(None),
        done: tokio::sync::Notify::new(),
    });
    let _sub = c.watch_terminal("owner-1".into(), rec.clone()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), rec.done.notified())
        .await
        .unwrap();
    let got = rec.updates.lock().unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].lines[0].text, "$ ");
    assert!(rec.error.lock().unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn terminal_watch_locked_event_delivers_http_403() {
    let c = client(&fake().await, Some("tok"));
    let rec = Arc::new(Recorder {
        updates: Mutex::new(Vec::new()),
        error: Mutex::new(None),
        done: tokio::sync::Notify::new(),
    });
    let _sub = c
        .watch_terminal("owner-locked".into(), rec.clone())
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), rec.done.notified())
        .await
        .unwrap();
    assert!(rec.updates.lock().unwrap().is_empty());
    assert!(matches!(
        &*rec.error.lock().unwrap(),
        Some(FfiError::Http { status: 403, .. })
    ));
}

struct PanickingRecorder {
    error: Mutex<Option<FfiError>>,
    done: tokio::sync::Notify,
}

impl TerminalListener for PanickingRecorder {
    #[allow(
        clippy::panic,
        reason = "test verifies panic guard on foreign listener"
    )]
    fn on_update(&self, _: TerminalUpdateInfo) {
        panic!("swift listener panicked");
    }
    fn on_closed(&self, error: Option<FfiError>) {
        *self.error.lock().unwrap() = error;
        self.done.notify_one();
    }
}

async fn watch_result(
    c: &cooee_ffi::client::CooeeClient,
    name: &str,
) -> (Vec<TerminalUpdateInfo>, Option<FfiError>) {
    let rec = Arc::new(Recorder {
        updates: Mutex::new(Vec::new()),
        error: Mutex::new(None),
        done: tokio::sync::Notify::new(),
    });
    let _sub = c.watch_terminal(name.into(), rec.clone()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), rec.done.notified())
        .await
        .unwrap();
    let updates = rec.updates.lock().unwrap().clone();
    let error = rec.error.lock().unwrap().clone();
    (updates, error)
}

async fn terminal_fault_server() -> String {
    use axum::body::{Body, Bytes};
    use axum::http::StatusCode;
    use futures_util::stream;

    let app = Router::new()
        .route(
            "/api/v1/terminals/broken/watch",
            get(|| async {
                use futures_util::stream::StreamExt;
                let first = stream::once(async {
                    Ok::<_, std::io::Error>(Bytes::from_static(
                        b"event: screen\ndata: {\"full\":true,\"rows\":1,\"cols\":80,\"cursor_row\":0,\"cursor_col\":0,\"lines\":[{\"row\":0,\"text\":\"ok\"}]}\n\n",
                    ))
                });
                let fail = stream::once(async {
                    tokio::task::yield_now().await;
                    Err(std::io::Error::other("mid-stream disconnect"))
                });
                (
                    [(header::CONTENT_TYPE, "text/event-stream")],
                    Body::from_stream(first.chain(fail)),
                )
            }),
        )
        .route(
            "/api/v1/terminals/huge-err/watch",
            get(|| async {
                (
                    StatusCode::FORBIDDEN,
                    [("cooee-error", "1")],
                    vec![b'x'; 1 << 20],
                )
            }),
        )
        .route(
            "/api/v1/terminals/owner-1/watch",
            get(|| async { ([(header::CONTENT_TYPE, "text/event-stream")], TERM_SSE) }),
        );
    serve(app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn terminal_watch_surfaces_chunk_errors_and_caps_refusals() {
    let c = client(&terminal_fault_server().await, Some("tok"));
    let (updates, err) = watch_result(&c, "broken").await;
    assert_eq!(updates.len(), 1);
    assert!(matches!(err, Some(FfiError::Network { .. })));

    let (_, huge_err) = watch_result(&c, "huge-err").await;
    assert!(matches!(
        huge_err,
        Some(FfiError::Http { status: 403, ref text }) if text.len() <= (64 << 10) && !text.is_empty()
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn terminal_watch_guards_panicking_foreign_listener() {
    let c = client(&terminal_fault_server().await, Some("tok"));
    let fragile = Arc::new(PanickingRecorder {
        error: Mutex::new(None),
        done: tokio::sync::Notify::new(),
    });
    let _sub = c.watch_terminal("owner-1".into(), fragile.clone()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), fragile.done.notified())
        .await
        .unwrap();
    assert!(matches!(
        &*fragile.error.lock().unwrap(),
        Some(FfiError::Local { .. })
    ));
}
