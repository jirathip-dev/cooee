#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use axum::Router;
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{delete, get};
use cooee_ffi::models::{AsksModeKind, NewRuleInput, RuleEffectKind};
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
        .route("/api/v1/connectors", get(|| async { json(CONNECTORS) }));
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
async fn settings_and_connectors_roundtrip() {
    let c = client(&fake().await, Some("tok"));

    let signins = c.signins().await.unwrap();
    assert_eq!(signins[0].windows[0].id, "session");
    let devices = c.devices().await.unwrap();
    assert!(devices[0].me);
    let connectors = c.connectors().await.unwrap();
    assert_eq!(connectors.connectors[0].label, "Linear");
    assert_eq!(connectors.catalogue[0].label, "Notion");
}
