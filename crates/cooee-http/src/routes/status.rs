//! `GET /health` and `GET /status`: open to any client of this cooee's names (the gate still refuses foreign
//! hosts), so an unpaired app can tell the server is up and whether it restarted.

use axum::{Router, extract::State};
use cooee_core::{
    api::{Health, Status},
    ops,
};

use crate::{
    http::{AppState, Json, Paired, now},
    routing::get,
};

async fn health() -> Json<Health> {
    Json(crate::health())
}

pub(crate) async fn status(State(app): State<AppState>, me: Option<Paired>) -> Json<Status> {
    let data = app.data.0.clone();
    let jsonl = app.crashes.clone();
    let instance = app.config.instance.clone();
    let crashed =
        tokio::task::spawn_blocking(move || crate::crash::last_for(&data, &jsonl, &instance))
            .await
            .unwrap_or(0);
    Json(Status {
        service: ops::SERVICE.to_owned(),
        ok: true,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        started: app.started,
        started_at: ops::rfc3339(app.started),
        status: "ok".to_owned(),
        message: String::new(),
        now: now(),
        paired: me.is_some(),
        crashed,
    })
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route("/status", get(status))
}
