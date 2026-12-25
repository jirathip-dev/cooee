use axum::{
    Router,
    extract::{Path, State},
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use cooee_core::{
    Item, Queued,
    api::{Act, Approve, Message, QueuedRef},
};

use crate::{
    HubError,
    http::{Answer, AppState, Json, Paired, Result, blocking, facts, now, off, plain},
    routing::post,
    turns::{Again, uploads},
};

async fn again<T: Send + 'static>(
    app: &AppState,
    id: String,
    f: impl FnOnce(&Again) -> Result<T, HubError> + Send + 'static,
) -> Result<Answer<T>> {
    let a = Again::of(&app.turns(), id);
    Ok(Answer(off(move || f(&a)).await))
}

async fn retry(State(app): State<AppState>, Path(id): Path<String>) -> Result<Answer<()>> {
    again(&app, id, Again::retry).await
}

async fn restart(State(app): State<AppState>, Path(id): Path<String>) -> Result<Answer<()>> {
    again(&app, id, Again::restart).await
}

async fn forget(State(app): State<AppState>, Path(id): Path<String>) -> Result<Answer<()>> {
    again(&app, id, Again::forget).await
}

async fn send(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(m): Json<Message>,
) -> Result<Answer<Item>> {
    again(&app, id, move |a| {
        a.send((&m.text, &m.random_id.0), &uploads(&m.files)?, m.via)
    })
    .await
}

async fn queue(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(m): Json<Message>,
) -> Result<Answer<Vec<Queued>>> {
    let done = blocking(&app.hub, move |hub| {
        hub.queue(&id, &m.text, &m.random_id.0, &uploads(&m.files)?, m.via)
    });
    Ok(Answer(done.await))
}

async fn unqueue(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(q): Json<QueuedRef>,
) -> Result<Answer<Vec<Queued>>> {
    let done = blocking(&app.hub, move |hub| hub.unqueue(&id, &q.random_id, false));
    Ok(Answer(done.await))
}

async fn steer(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(q): Json<QueuedRef>,
) -> Result<Answer<Vec<Queued>>> {
    let done = blocking(&app.hub, move |hub| hub.unqueue(&id, &q.random_id, true));
    Ok(Answer(done.await))
}

async fn approve(
    State(app): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    me: Paired,
    Json(a): Json<Approve>,
) -> Result<Response> {
    if let Some(needs) = app.hub.proof(&id, a.item, &a.option) {
        let Some(p) = a.passkey.as_ref() else {
            return plain(403, needs);
        };
        if let Err(why) = app
            .pairing
            .assert(&app.devices(), &facts(&headers), p, now())?
        {
            return plain(403, why);
        }
    }
    let by = me.0.label.clone();
    let done = again(&app, id, move |again| {
        let picked = (a.item, a.option.as_str(), a.value.as_deref());
        again.approve(picked, &by)
    });
    Ok(done.await?.into_response())
}

async fn act(
    State(app): State<AppState>,
    Path(id): Path<String>,
    me: Paired,
    Json(a): Json<Act>,
) -> Result<Answer<()>> {
    let by = me.0.label.clone();
    again(&app, id, move |again| again.act(a.item, &a.answer, &by)).await
}

async fn cancel(State(app): State<AppState>, Path(id): Path<String>) -> Result<Answer<()>> {
    Ok(Answer(blocking(&app.hub, move |hub| hub.cancel(&id)).await))
}

async fn close(State(app): State<AppState>, Path(id): Path<String>) -> Result<Answer<()>> {
    Ok(Answer(blocking(&app.hub, move |hub| hub.close(&id)).await))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/threads/{id}/retry", post(retry))
        .route("/threads/{id}/restart", post(restart))
        .route("/threads/{id}/forget", post(forget))
        .route("/threads/{id}/send", post(send))
        .route("/threads/{id}/queue", post(queue))
        .route("/threads/{id}/unqueue", post(unqueue))
        .route("/threads/{id}/steer", post(steer))
        .route("/threads/{id}/approve", post(approve))
        .route("/threads/{id}/act", post(act))
        .route("/threads/{id}/cancel", post(cancel))
        .route("/threads/{id}/close", post(close))
}
