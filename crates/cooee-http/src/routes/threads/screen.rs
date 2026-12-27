use std::{convert::Infallible, sync::Arc};

use axum::{
    Router,
    extract::{Path, State},
    response::sse::{Event, KeepAlive, Sse},
};
use cooee_core::api::Step;
use futures_util::{Stream, stream};

use crate::{
    http::{Answer, AppState, Json, Paired, Result, blocking},
    routing::{get, post},
};

async fn watch(
    State(app): State<AppState>,
    me: Paired,
    Path(id): Path<String>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    let hub = Arc::clone(&app.hub);
    let frames = hub.watch_screen(&id)?;
    let pictures = stream::unfold((hub, frames), |(hub, mut frames)| async move {
        let picture = hub.next_picture(&mut frames).await?;
        let event = Event::default().event("picture").data(picture);
        Some((Ok(event), (hub, frames)))
    });
    let pictures = app.revoked.until(me.0, pictures, None);
    Ok(Sse::new(pictures).keep_alive(KeepAlive::new()))
}

async fn take(State(app): State<AppState>, Path(id): Path<String>) -> Result<Answer<()>> {
    let done = blocking(&app.hub, move |hub| hub.take_screen(&id));
    Ok(Answer(done.await))
}

async fn input(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(steps): Json<Vec<Step>>,
) -> Result<Answer<()>> {
    let done = blocking(&app.hub, move |hub| hub.use_screen(&id, &steps));
    Ok(Answer(done.await))
}

async fn done(State(app): State<AppState>, Path(id): Path<String>) -> Result<Answer<()>> {
    let done = blocking(&app.hub, move |hub| hub.done_screen(&id));
    Ok(Answer(done.await))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/threads/{id}/screen", get(watch))
        .route("/threads/{id}/screen/take", post(take))
        .route("/threads/{id}/screen/input", post(input))
        .route("/threads/{id}/screen/done", post(done))
}
