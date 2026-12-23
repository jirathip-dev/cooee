//! Settings › Storage (`GET /storage`, `POST /storage/prune`) and the app's own timings for `perf.log`
//! (`POST /perf`).

use std::sync::Arc;

use axum::{
    Router,
    extract::State,
    response::{IntoResponse, Response},
};
use cooee_core::{
    api::{Pruned, Said, Timing},
    storage::Storage,
};

use crate::{
    Hub,
    http::{Answer, AppState, Json, Result, blocking, plain},
    routing::{get, post},
};

async fn storage(State(app): State<AppState>) -> Result<Answer<Storage>> {
    Ok(Answer(blocking(&app.hub, Hub::storage).await))
}

async fn prune(State(app): State<AppState>) -> Result<Answer<Pruned>> {
    let config = Arc::clone(&app.config);
    let done = blocking(&app.hub, move |hub| {
        let pruned = hub.prune(&config)?;
        let storage = hub.storage()?;
        Ok(Pruned { pruned, storage })
    });
    Ok(Answer(done.await))
}

async fn perf(Json(t): Json<Timing>) -> Result<Response> {
    let known = cooee_core::perf::BUDGETS.iter().any(|(n, _)| *n == t.name)
        || cooee_core::perf::is_screen_timing(&t.name);
    if t.ms > 600_000 || !known {
        return plain(
            400,
            "A timing is tap, event, echo, or first, fresh or kept and a screen, under 10 minutes.",
        );
    }
    cooee_core::perf::client(&t.name, t.ms);
    Ok(Json(Said::new("ok")).into_response())
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/storage", get(storage))
        .route("/storage/prune", post(prune))
        .route("/perf", post(perf))
}
