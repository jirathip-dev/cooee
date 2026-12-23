//! Chief's MCP calls from its proxy (`cooee mcp proxy`), open past the gate and checked by the thread's token:
//! its tools (`POST /mcp/agent/chief/tools`, MCP's tool list) and a call (`POST /mcp/agent/chief`, `show` drawing a
//! card in the chat). MCP's tool schemas and arguments are its own free-form JSON.

use std::sync::Arc;

use axum::{Router, extract::State, http::HeaderMap};
use cooee_core::api::ChiefAsk;
use serde_json::Value;

use crate::{
    HubError,
    chief::{self, Desk},
    http::{Answer, AppState, Json, Result, bearer, blocking},
    routing::post,
};

async fn tools(
    State(app): State<AppState>,
    headers: HeaderMap,
    Json(a): Json<ChiefAsk>,
) -> Result<Answer<Vec<Value>>> {
    let token = bearer(&headers);
    let done = blocking(&app.hub, move |hub| {
        let me = (a.thread.as_str(), token.as_str());
        Ok([chief::list(hub, me.0, me.1), hub.show_tools(me)].concat())
    });
    Ok(Answer(done.await))
}

async fn call(
    State(app): State<AppState>,
    headers: HeaderMap,
    Json(a): Json<ChiefAsk>,
) -> Result<Answer<String>> {
    let token = bearer(&headers);
    let args = a.server.get("arguments").cloned().unwrap_or_default();
    if a.server.get("tool").and_then(Value::as_str) == Some("show") {
        let shown = blocking(&app.hub, move |hub| hub.show((&a.thread, &token), &args));
        return Ok(Answer(shown.await));
    }
    let desk = Desk {
        hub: Arc::clone(&app.hub),
        runner: Arc::clone(&app.runner),
        config: Arc::clone(&app.config),
        data: app.data.0.clone(),
        dir: app.data.1.clone().unwrap_or_default(),
    };
    let done =
        tokio::task::spawn_blocking(move || chief::call(&desk, (&a.thread, &token), &a.server));
    let done = done.await.map_err(|e| HubError::Refused(e.to_string()));
    Ok(Answer(done.and_then(|r| r)))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/mcp/agent/chief/tools", post(tools))
        .route("/mcp/agent/chief", post(call))
}
