//! The typed SSE streams: a thread's page events (`/threads/{id}/events`, replayed after `Last-Event-ID` or
//! `?since=`; a too-old cursor gets one `reset` and the stream ends) and the home stream (`/events`, also at the
//! legacy `/home/events`) of `changed`. Each event's name is [`StreamEvent::name`] and its data
//! [`StreamEvent::data`], through core's codec; the legacy blocks `/stream` is gone.

use std::{convert::Infallible, sync::Arc};

use axum::{
    Router,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::HeaderMap,
    response::sse::{Event, KeepAlive, Sse},
};
use cooee_core::api::{Empty, Since, StreamEvent};
use futures_util::{Stream, StreamExt, stream};
use tokio::sync::broadcast::error::RecvError;

use crate::{
    Hub, Out, Resume,
    http::{ApiError, AppState, Result, header},
    routing::get,
};

fn event(e: &StreamEvent) -> Event {
    let data = e.data().unwrap_or_else(|why| {
        cooee_core::note!("cooee: encoding a {} event: {why}", e.name());
        "{}".to_owned()
    });
    Event::default().event(e.name()).data(data)
}

fn sse(hub: &Hub, out: &Out) -> Event {
    event(&out.event).id(hub.event_id(out))
}

async fn thread(
    State(app): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    query: Result<Query<Since>, QueryRejection>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    let cursor = header(&headers, "last-event-id")
        .map(str::to_owned)
        .or_else(|| query.ok().and_then(|Query(q)| q.since))
        .unwrap_or_default();
    let hub = Arc::clone(&app.hub);
    let (resume, rx) = hub
        .subscribe(&id, &cursor)
        .map_err(|_| ApiError::not_found())?;
    let (first, live): (Vec<Event>, bool) = match resume {
        Resume::Replay(outs) => (outs.iter().map(|o| sse(&hub, o)).collect(), true),
        Resume::Reset => (vec![event(&StreamEvent::Reset(Empty {}))], false),
    };
    let rest = stream::unfold((hub, rx, live), |(hub, mut rx, live)| async move {
        if !live {
            return None;
        }
        match rx.recv().await {
            Ok(out) => Some((Ok(sse(&hub, &out)), (hub, rx, live))),
            Err(RecvError::Lagged(_) | RecvError::Closed) => None,
        }
    });
    let all = stream::iter(first.into_iter().map(Ok)).chain(rest);
    Ok(Sse::new(all).keep_alive(KeepAlive::new()))
}

async fn home(State(app): State<AppState>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rest = stream::unfold(app.hub.home(), |mut rx| async move {
        match rx.recv().await {
            Ok(()) | Err(RecvError::Lagged(_)) => Some(((), rx)),
            Err(RecvError::Closed) => None,
        }
    });
    let all = stream::iter([()]).chain(rest);
    let all = all.map(|()| Ok(event(&StreamEvent::Changed(Empty {}))));
    Sse::new(all).keep_alive(KeepAlive::new())
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/threads/{id}/events", get(thread))
        .route("/events", get(home))
        .route("/home/events", get(home))
}
