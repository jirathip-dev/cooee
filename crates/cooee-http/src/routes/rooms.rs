//! Rooms (#154): a new room (`POST /rooms`) and its seats (`POST /threads/{id}/members`).

use axum::{
    Router,
    extract::{Path, State},
};
use cooee_core::api::{Created, NewRoom, Seat};

use crate::{
    http::{Answer, AppState, Json, Result, blocking, threads},
    routing::post,
};

async fn create(State(app): State<AppState>, Json(r): Json<NewRoom>) -> Result<Answer<Created>> {
    let id = blocking(&app.hub, move |hub| {
        hub.create_room(&r.title, &r.members, &r.random_id)
    });
    Ok(Answer(id.await.map(|id| Created { id })))
}

async fn members(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(m): Json<Seat>,
) -> Result<Answer<Vec<String>>> {
    let done = blocking(&app.hub, move |hub| {
        hub.member(&id, &m.persona, m.remove, m.at)
    });
    Ok(Answer(done.await))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/rooms", post(create)).merge(threads(
        Router::new().route("/threads/{id}/members", post(members)),
    ))
}
