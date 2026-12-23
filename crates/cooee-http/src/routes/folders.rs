//! Settings › Folders: browse (`GET /folders`), add or remove a root (`POST /roots`), make a folder
//! (`POST /folders/new`).

use std::path::PathBuf;

use axum::{
    Router,
    extract::{Query, State, rejection::QueryRejection},
};
use cooee_core::api::{Browse, Listing, NewFolder, Root};

use crate::{
    http::{Answer, AppState, Json, Result, blocking},
    routing::{get, post},
};

async fn browse(
    State(app): State<AppState>,
    q: Result<Query<Browse>, QueryRejection>,
) -> Result<Answer<Listing>> {
    let q = q.ok().map(|Query(q)| q);
    let (path, hidden) = q.map_or((None, false), |q| (q.path, q.hidden.is_some()));
    let done = blocking(&app.hub, move |hub| hub.browse(path.as_deref(), hidden));
    Ok(Answer(done.await))
}

async fn root(State(app): State<AppState>, Json(r): Json<Root>) -> Result<Answer<Vec<PathBuf>>> {
    let done = blocking(&app.hub, move |hub| hub.set_root(&r.path, !r.remove));
    Ok(Answer(done.await))
}

async fn new_folder(
    State(app): State<AppState>,
    Json(f): Json<NewFolder>,
) -> Result<Answer<PathBuf>> {
    let done = blocking(&app.hub, move |hub| hub.new_folder(&f.parent, &f.name));
    Ok(Answer(done.await))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/folders", get(browse))
        .route("/roots", post(root))
        .route("/folders/new", post(new_folder))
}
