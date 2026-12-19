//! `GET /health` and `GET /status`: open to any client of this cooee's names (the gate still refuses foreign
//! hosts), so an unpaired app can tell the server is up and whether it restarted.

use axum::{Router, extract::State, routing::get};
use cooee_core::api::{Health, Status};

use crate::http::{AppState, Json, Paired, now};

async fn health() -> Json<Health> {
    Json(crate::health())
}

async fn status(State(app): State<AppState>, me: Option<Paired>) -> Json<Status> {
    let data = app.data.0.clone();
    let crashed = tokio::task::spawn_blocking(move || crate::crash::last(&data))
        .await
        .unwrap_or(0);
    Json(Status {
        ok: true,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        started: app.started,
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
