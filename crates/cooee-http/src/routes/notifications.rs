use std::{convert::Infallible, sync::Arc};

use axum::{
    Router,
    extract::State,
    http::HeaderMap,
    response::sse::{Event, KeepAlive, Sse},
};
use cooee_core::api::{Empty, Here, Said, StreamEvent};
use cooee_hub::Told;
use futures_util::{Stream, StreamExt, stream};

use super::events::event;
use crate::{
    Hub,
    http::{AppState, Json, Paired, header},
    routing::{delete, get, post},
};

fn sse(told: &Told) -> Event {
    event(&told.event).id(told.id.to_string())
}

async fn alerts(
    State(app): State<AppState>,
    me: Paired,
    headers: HeaderMap,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let since = header(&headers, "last-event-id").and_then(|id| id.parse().ok());
    let mut listening = app.hub.listen(&me.0.id, since);
    let start = event(&StreamEvent::Changed(Empty {})).id(listening.from.to_string());
    let missed = std::mem::take(&mut listening.missed);
    let first: Vec<Event> = [start].into_iter().chain(missed.iter().map(sse)).collect();
    let device = me.0.id.clone();
    let rest = stream::unfold((listening, device), |(mut listening, device)| async move {
        loop {
            let told = listening.rx.recv().await.ok()?;
            if told.reaches(&device) {
                return Some((sse(&told), (listening, device)));
            }
        }
    });
    let all = stream::iter(first).chain(rest).map(Ok);
    let all = app.revoked.until(me.0, all, None);
    Sse::new(all).keep_alive(KeepAlive::new())
}

async fn here(State(hub): State<Arc<Hub>>, me: Paired, Json(here): Json<Here>) -> Json<Said> {
    hub.mac_here(&me.0.id, Some(here));
    Json(Said::new("alerts come to this Mac"))
}

async fn away(State(hub): State<Arc<Hub>>, me: Paired) -> Json<Said> {
    hub.mac_here(&me.0.id, None);
    Json(Said::new("alerts go to every device"))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/notifications/events", get(alerts))
        .route("/notifications/here", post(here).merge(delete(away)))
}
