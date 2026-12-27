use std::time::Duration;

use axum::{
    Router,
    extract::{DefaultBodyLimit, State},
    http::HeaderMap,
};
use cooee_core::{
    FILE_MAX, Item,
    api::{AgentAsk, FileSend, PersonaUpdate, SecretAsk, SkillProposal},
    mail::MailAsk,
    mcp::{Grant, Proposal},
    memory,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{
    Hub, HubError,
    http::{Answer, AppState, Json, Result, bearer, blocking},
    recipe::refused,
    routing::post,
};

async fn asked<T: Send + 'static>(
    app: &AppState,
    (headers, a): (&HeaderMap, AgentAsk),
    f: impl FnOnce(&Hub, (&str, &str), Value) -> Result<T, HubError> + Send + 'static,
) -> Result<Answer<T>> {
    let token = bearer(headers);
    let done = blocking(&app.hub, move |hub| f(hub, (&a.thread, &token), a.server)).await;
    Ok(Answer(done))
}

fn args<T: DeserializeOwned>(v: Value) -> Result<T, HubError> {
    serde_json::from_value(v).map_err(refused)
}

fn text(s: &Value, k: &str) -> String {
    s.get(k)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn number(s: &Value, k: &str) -> Option<u64> {
    s.get(k).and_then(Value::as_u64)
}

async fn ask(
    State(app): State<AppState>,
    h: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<String>> {
    asked(&app, (&h, a), |hub, me, s| {
        let wait = Duration::from_secs(number(&s, "timeout").unwrap_or(300).min(600));
        hub.ask_persona(me, &text(&s, "persona"), &text(&s, "message"), wait)
    })
    .await
}

async fn mail(
    State(app): State<AppState>,
    h: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<String>> {
    asked(&app, (&h, a), |hub, (id, token), s| {
        hub.mail(id, token, args::<MailAsk>(s)?)
    })
    .await
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Scope {
    #[default]
    Persona,
    Owner,
    Log,
}

#[derive(Deserialize)]
struct Remember {
    #[serde(default)]
    scope: Scope,
    #[serde(flatten)]
    edit: memory::Edit,
}

async fn remember(
    State(app): State<AppState>,
    h: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<String>> {
    asked(&app, (&h, a), |hub, (id, token), s| {
        let r: Remember =
            serde_json::from_value(s).map_err(|e| refused(format!("remember: {e}")))?;
        let e = r.edit;
        match r.scope {
            Scope::Log => hub.work_log(id, token, None, e.text.as_deref().unwrap_or_default()),
            Scope::Owner => hub.propose_owner(id, token, e),
            Scope::Persona => hub.remember(id, token, &e),
        }
    })
    .await
}

async fn history(
    State(app): State<AppState>,
    h: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<String>> {
    asked(&app, (&h, a), |hub, (id, token), s| {
        let day = text(&s, "log");
        if !day.is_empty() {
            return hub.work_log(id, token, Some(&day), "");
        }
        let limit = usize::try_from(number(&s, "limit").unwrap_or(5)).unwrap_or(5);
        let (query, whose) = (text(&s, "query"), text(&s, "persona"));
        hub.history(
            (id, token, &whose),
            (&query, limit),
            &text(&s, "thread"),
            number(&s, "before"),
        )
    })
    .await
}

async fn persona(
    State(app): State<AppState>,
    h: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<String>> {
    asked(&app, (&h, a), |hub, (id, token), s| {
        hub.update_persona(id, token, &args::<PersonaUpdate>(s)?)
    })
    .await
}

async fn skill(
    State(app): State<AppState>,
    h: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<String>> {
    asked(&app, (&h, a), |hub, me, s| {
        if let Some(name) = s.get("read").and_then(Value::as_str) {
            return hub.read_skill(me, name);
        }
        let p: SkillProposal =
            serde_json::from_value(s.get("propose").cloned().unwrap_or_default())
                .map_err(|_| refused("give read or propose"))?;
        hub.propose_skill(me, &p).map(|_| {
            "Proposed. The owner sees a card; nothing is saved until they approve it.".to_owned()
        })
    })
    .await
}

async fn propose(
    State(app): State<AppState>,
    h: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<Item>> {
    asked(&app, (&h, a), |hub, (id, token), s| {
        hub.propose(id, token, args::<Proposal>(s)?)
    })
    .await
}

async fn grant(
    State(app): State<AppState>,
    h: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<Grant>> {
    asked(&app, (&h, a), |hub, (id, token), s| {
        hub.grant(id, token, s.as_str().unwrap_or_default())
    })
    .await
}

async fn call(
    State(app): State<AppState>,
    h: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<()>> {
    asked(&app, (&h, a), |hub, me, s| {
        hub.call(me, (&text(&s, "server"), &text(&s, "tool")))
    })
    .await
}

async fn react(
    State(app): State<AppState>,
    h: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<String>> {
    asked(&app, (&h, a), |hub, me, s| {
        hub.bot_react(me, number(&s, "message"), &text(&s, "emoji"))
    })
    .await
}

async fn secret(
    State(app): State<AppState>,
    h: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<String>> {
    asked(&app, (&h, a), |hub, (id, token), s| {
        hub.secret(id, token, args::<SecretAsk>(s)?)
    })
    .await
}

async fn file(
    State(app): State<AppState>,
    h: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<String>> {
    asked(&app, (&h, a), |hub, me, s| {
        hub.send_file(me, args::<FileSend>(s)?)
    })
    .await
}

pub(super) fn routes() -> Router<AppState> {
    let file = Router::new()
        .route("/mcp/agent/file", post(file))
        .layer(DefaultBodyLimit::max(FILE_MAX / 3 * 4 + (64 << 10)));
    Router::new()
        .merge(file)
        .route("/mcp/agent/ask", post(ask))
        .route("/mcp/agent/mail", post(mail))
        .route("/mcp/agent/remember", post(remember))
        .route("/mcp/agent/history", post(history))
        .route("/mcp/agent/persona", post(persona))
        .route("/mcp/agent/skill", post(skill))
        .route("/mcp/agent/propose", post(propose))
        .route("/mcp/agent/grant", post(grant))
        .route("/mcp/agent/call", post(call))
        .route("/mcp/agent/react", post(react))
        .route("/mcp/agent/secret", post(secret))
}
