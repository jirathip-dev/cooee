#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use axum::Router;
use axum::body::Bytes;
use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use cooee_ffi::models::{AccountState, login_opening};
use cooee_proto::api::{AccountRef, Empty, LoginCode, LoginStart, codec};
use cooee_proto::logins::{SignInStep, View};

use crate::common::{client, refused, serve};

const SIGNINS: &str = r#"[
  {"id":"claude/work","title":"claude · a@b.example","state":"ready","bots":["Chief","Writer"],"can_sign_out":true,
   "account":{"provider":"claude","name":"work","who":"a@b.example","usage":{"windows":[
     {"id":"5h","used_pct":34,"resets_at":null},{"id":"7d","used_pct":15,"resets_at":null}],"read_at":1700000000}}},
  {"id":"codex/default","title":"codex · main login","state":"signed-out","account":{"provider":"codex","name":"default"}},
  {"id":"codex/work","title":"codex · work","state":"signed-out","bots":["Planner"],"account":{"provider":"codex","name":"work"}},
  {"id":"gemini/work","title":"gemini · work","state":"drifted","bots":["Chief"],"account":{"provider":"gemini","name":"work"}}]"#;

fn answer(body: Vec<u8>) -> Response {
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body).into_response()
}

fn no(why: &'static str) -> Response {
    (StatusCode::BAD_REQUEST, [("cooee-error", "1")], why).into_response()
}

fn empty() -> Response {
    answer(codec::encode(&Empty {}).unwrap())
}

async fn view(Path(provider): Path<String>) -> Response {
    let link = Some("https://auth.example/device".to_owned());
    let view = match provider.as_str() {
        "codex" => View {
            step: SignInStep::EnterCode,
            link,
            code: Some("KMRT-28VX".to_owned()),
            why: None,
        },
        "claude" => View {
            step: SignInStep::PasteCode,
            link,
            ..View::default()
        },
        _ => SignInStep::Unclear.into_view(),
    };
    answer(codec::encode(&view).unwrap())
}

async fn start(Path(provider): Path<String>, body: Bytes) -> Response {
    let asked: LoginStart = codec::decode(&body).unwrap();
    match (provider.as_str(), asked.account.as_deref(), asked.new) {
        ("codex", Some("default"), false) => empty(),
        _ => no("Another sign-in is open."),
    }
}

async fn send(body: Bytes) -> Response {
    let LoginCode { text } = codec::decode(&body).unwrap();
    if text == "abc#123" {
        return empty();
    }
    no("Paste the code first.")
}

async fn sign_out(body: Bytes) -> Response {
    let AccountRef { account } = codec::decode(&body).unwrap();
    if account == "work" {
        return empty();
    }
    no("Sign out of Claude on the Mini itself.")
}

async fn fake() -> String {
    let app = Router::new()
        .route("/api/v1/signins", get(|| async { answer(SIGNINS.into()) }))
        .route("/api/v1/logins/{provider}", post(start).get(view))
        .route("/api/v1/logins/claude/send", post(send))
        .route("/api/v1/logins/claude/cancel", post(|| async { empty() }))
        .route("/api/v1/logins/claude/signout", post(sign_out));
    serve(app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_row_says_the_provider_the_account_the_week_and_who_uses_it() {
    let rows = client(&fake().await, Some("tok")).signins().await.unwrap();
    let said = |i: usize| (rows[i].name.as_str(), rows[i].about.as_str());
    assert_eq!(
        said(0),
        ("Claude", "Signed in · work account · 15% of this week used")
    );
    assert_eq!(said(1), ("ChatGPT", "Not signed in"));
    assert!(rows[0].can_sign_out && !rows[1].can_sign_out);
    assert_eq!(rows[1].state, AccountState::SignedOut);
    assert_eq!(
        rows[0].sign_out_says,
        "Chief and Writer use this account and can’t work until you sign in again."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_signed_out_account_that_a_bot_uses_needs_a_sign_in() {
    let rows = client(&fake().await, Some("tok")).signins().await.unwrap();
    let needs: Vec<_> = rows
        .iter()
        .map(|r| (r.id.as_str(), r.needs_sign_in))
        .collect();
    assert_eq!(
        needs,
        [
            ("claude/work", false),
            ("codex/default", false),
            ("codex/work", true),
            ("gemini/work", true)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_carries_the_code_or_asks_for_one_and_its_debug_text_holds_no_secret() {
    let c = client(&fake().await, Some("tok"));
    let opening = login_opening("codex");
    assert_eq!(
        (opening.title.as_str(), opening.step),
        ("Sign in to ChatGPT", SignInStep::Starting)
    );
    c.login_start("codex".into(), Some("default".into()), false)
        .await
        .unwrap();
    let card = c.login_view("codex".into()).await.unwrap();
    assert_eq!(card.code.as_deref(), Some("KMRT-28VX"));
    assert!(card.says.starts_with("Open the page on this device"));
    let shown = format!("{card:?}");
    assert!(!shown.contains("KMRT") && !shown.contains("auth.example"));
    let card = c.login_view("claude".into()).await.unwrap();
    assert_eq!((card.step, card.code), (SignInStep::PasteCode, None));
    let card = c.login_view("other".into()).await.unwrap();
    assert!(card.says.contains("Try again"), "{}", card.says);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_start_code_or_sign_out_says_why() {
    let c = client(&fake().await, Some("tok"));
    let new = c.login_start("claude".into(), None, true).await;
    assert_eq!(new, Err(refused(400, "Another sign-in is open.")));
    let send = |text: &str| c.login_send("claude".into(), text.into());
    assert_eq!(send("abc#123").await, Ok(()));
    assert_eq!(send("").await, Err(refused(400, "Paste the code first.")));
    let out = |account: &str| c.login_signout("claude".into(), account.into());
    assert_eq!(out("work").await, Ok(()));
    let why = "Sign out of Claude on the Mini itself.";
    assert_eq!(out("default").await, Err(refused(400, why)));
    assert_eq!(c.login_cancel("claude".into()).await, Ok(()));
}
