//! Streams against a fake cooee that drops and refuses them: a thread stream resumes from its last id (`since` and
//! `Last-Event-ID`, an empty `id:` keeping it) and reports `Reconnecting` then `Live`, skipping an undecodable frame
//! rather than reconnecting on it; the home stream reloads on each `changed` (not on a `hello` or unnamed frame) and
//! once as it goes down, reports going down once however many retries fail, rides out a passing refusal and ends on
//! a `401` or `404`, a clean close being a reconnect the app hears; a redirect is a refusal; a cancelled stream
//! falls silent; and a panicking listener ends it.
#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::common::{Ear, Heard, client, refused, serve, until_end};
use axum::Router;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use cooee_ffi::models::ConnectionState;
use cooee_ffi::stream::EventListener;
use cooee_ffi::{FfiError, StreamEvent};

/// A request's `since` and `Last-Event-ID`.
type Asked = (String, Option<String>);

/// Each request's `since` and `Last-Event-ID`, and how many came.
#[derive(Clone, Default)]
struct Seen {
    asked: Arc<Mutex<Vec<Asked>>>,
    count: Arc<AtomicUsize>,
}

fn sse(body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, "text/event-stream")], body).into_response()
}

fn marked(status: StatusCode, text: &'static str) -> Response {
    (status, [("cooee-error", "1")], text).into_response()
}

/// Two events (the second with an empty `id:`) then a close, a `503`, then a `reset`.
async fn thread(
    State(seen): State<Seen>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let since = q.get("since").cloned().unwrap_or_default();
    let resume = headers
        .get("last-event-id")
        .map(|v| v.to_str().unwrap().to_owned());
    seen.asked.lock().unwrap().push((since, resume));
    match seen.count.fetch_add(1, Ordering::SeqCst) {
        0 => sse(concat!(
            "id: 5\nevent: text\ndata: {\"text\":\"a\"}\n\n",
            "id:\nevent: text\ndata: {\"text\":\"b\"}\n\n"
        )),
        1 => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        _ => sse("id: 6\nevent: reset\ndata: {}\n\n"),
    }
}

/// A `hello`, an unnamed frame and a `changed`, then a close, a `503`, a `429`, a refusal, then `changed`s again.
async fn home(State(seen): State<Seen>) -> Response {
    match seen.count.fetch_add(1, Ordering::SeqCst) {
        0 => sse(concat!(
            "event: hello\ndata: {}\n\n",
            "data: {}\n\n",
            "event: changed\ndata: {}\n\n"
        )),
        1 => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        2 => StatusCode::TOO_MANY_REQUESTS.into_response(),
        3 => marked(StatusCode::FORBIDDEN, "Pair first."),
        _ => sse("event: changed\ndata: {}\n\n"),
    }
}

/// An undecodable frame without an id between two good ones, then a close, then a `reset`.
async fn garbled(State(seen): State<Seen>, Query(q): Query<HashMap<String, String>>) -> Response {
    let since = q.get("since").cloned().unwrap_or_default();
    seen.asked.lock().unwrap().push((since, None));
    match seen.count.fetch_add(1, Ordering::SeqCst) {
        0 => sse(concat!(
            "id: 2\nevent: text\ndata: {\"text\":\"a\"}\n\n",
            "event: text\ndata: not json\n\n",
            "id: 3\nevent: text\ndata: {\"text\":\"b\"}\n\n"
        )),
        _ => sse("id: 4\nevent: reset\ndata: {}\n\n"),
    }
}

/// The home stream of a device the server no longer knows.
async fn unpaired() -> Response {
    marked(StatusCode::UNAUTHORIZED, "pair this device first")
}

/// Many `changed`s in one chunk, again and again.
async fn chatty() -> Response {
    sse(concat!(
        "event: changed\ndata: {}\n\n",
        "event: changed\ndata: {}\n\n",
        "event: changed\ndata: {}\n\n",
        "event: changed\ndata: {}\n\n"
    ))
}

async fn moved() -> Response {
    (
        StatusCode::FOUND,
        [(header::LOCATION, "https://elsewhere/")],
    )
        .into_response()
}

/// A server with only `garbled` threads, or (`unpaired`) a home stream that refuses with a `401`.
async fn odd(seen: Seen, unpaired_home: bool) -> String {
    let mut app = Router::new()
        .route("/api/v1/threads/{id}/events", get(garbled))
        .with_state(seen);
    if unpaired_home {
        app = app.route("/api/v1/events", get(unpaired));
    }
    serve(app).await
}

async fn fake(seen: Seen) -> String {
    let app = Router::new()
        .route("/api/v1/threads/{id}/events", get(thread))
        .route("/api/v1/events", get(home))
        .with_state(seen)
        .route("/api/v1/threads/chatty/events", get(chatty))
        .route("/api/v1/threads/moved/events", get(moved))
        .route("/api/v1/health", get(moved));
    serve(app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thread_stream_resumes_from_its_last_id_and_reports_reconnecting_then_live() {
    let seen = Seen::default();
    let (ear, rx) = Ear::new();
    let _sub = client(&fake(seen.clone()).await, Some("tok"))
        .events("t1".into(), String::new(), ear)
        .unwrap();
    let text = |t: &str| Heard::Event(StreamEvent::Text { text: t.into() });
    let want = [
        text("a"),
        text("b"),
        Heard::Connection(ConnectionState::Reconnecting),
        Heard::Connection(ConnectionState::Live),
        Heard::Event(StreamEvent::Reset),
        Heard::End(None),
    ];
    assert_eq!(until_end(&rx), want);
    let resumed = ("5".to_owned(), Some("5".to_owned()));
    assert_eq!(
        *seen.asked.lock().unwrap(),
        [(String::new(), None), resumed.clone(), resumed]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_undecodable_frame_is_skipped_not_reconnected_on() {
    let seen = Seen::default();
    let (ear, rx) = Ear::new();
    let _sub = client(&odd(seen.clone(), false).await, Some("tok"))
        .events("t1".into(), String::new(), ear)
        .unwrap();
    let text = |t: &str| Heard::Event(StreamEvent::Text { text: t.into() });
    // The server's clean close in between is a reconnect the app hears, not a silent `Live`.
    let want = [
        text("a"),
        text("b"),
        Heard::Connection(ConnectionState::Reconnecting),
        Heard::Connection(ConnectionState::Live),
        Heard::Event(StreamEvent::Reset),
        Heard::End(None),
    ];
    assert_eq!(until_end(&rx), want);
    let asked: Vec<_> = seen
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|a| a.0.clone())
        .collect();
    assert_eq!(asked, ["", "3"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_home_stream_ends_once_the_device_is_unpaired_or_no_cooee_is_there() {
    let (ear, rx) = Ear::new();
    let sub = client(&odd(Seen::default(), true).await, Some("tok"))
        .home_changes(ear)
        .unwrap();
    assert_eq!(
        until_end(&rx),
        [Heard::End(Some(refused(401, "pair this device first")))]
    );
    let (ear, rx) = Ear::new();
    let _sub = client(&odd(Seen::default(), false).await, Some("tok"))
        .home_changes(ear)
        .unwrap();
    assert_eq!(until_end(&rx), [Heard::End(Some(refused(404, "")))]);
    tokio::time::timeout(Duration::from_secs(5), async {
        while !sub.is_finished() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(sub.is_finished());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_home_stream_reloads_on_each_changed_and_once_going_down_and_rides_out_a_refusal() {
    let (ear, rx) = Ear::new();
    let _sub = client(&fake(Seen::default()).await, Some("tok"))
        .home_changes(ear)
        .unwrap();
    let changed = || Heard::Event(StreamEvent::Changed);
    let down = || Heard::Connection(ConnectionState::Reconnecting);
    // The `hello` and unnamed frames reload nothing; three failed retries are one `Reconnecting`.
    let want = [
        changed(),
        down(),
        changed(),
        Heard::Connection(ConnectionState::Live),
        changed(),
    ];
    let heard: Vec<_> = (0..want.len())
        .map(|_| rx.recv_timeout(Duration::from_secs(10)).unwrap())
        .collect();
    assert_eq!(heard, want);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_is_a_refusal_not_an_empty_answer() {
    let c = client(&fake(Seen::default()).await, Some("tok"));
    assert_eq!(c.health().await, Err(refused(302, "")));
    let (ear, rx) = Ear::new();
    let _sub = c.events("moved".into(), String::new(), ear).unwrap();
    assert_eq!(until_end(&rx), [Heard::End(Some(refused(302, "")))]);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_new_is_heard_once_cancel_returns() {
    let (ear, rx) = Ear::new();
    let sub = client(&fake(Seen::default()).await, Some("tok"))
        .events("chatty".into(), String::new(), ear)
        .unwrap();
    rx.recv_timeout(Duration::from_secs(10)).unwrap();
    sub.cancel();
    // Cancel doesn't wait: a call already past the gate may still land, but none starts after.
    tokio::time::timeout(Duration::from_secs(5), async {
        while !sub.is_finished() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    while rx.try_recv().is_ok() {}
    assert!(
        rx.recv_timeout(Duration::from_millis(150)).is_err(),
        "a listener call started after cancel"
    );
    assert!(sub.is_finished());
}

/// Panics on every event; records how the stream ended.
struct Fragile(Arc<Ear>);

impl EventListener for Fragile {
    #[allow(clippy::panic, reason = "a listener that panics")]
    fn on_event(&self, _: StreamEvent) {
        panic!("listener panicked");
    }
    fn on_connection(&self, state: ConnectionState) {
        self.0.on_connection(state);
    }
    fn on_end(&self, error: Option<FfiError>) {
        self.0.on_end(error);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_panicking_listener_ends_the_stream_instead_of_leaving_it_silent() {
    let (ear, rx) = Ear::new();
    let sub = client(&fake(Seen::default()).await, Some("tok"))
        .events("chatty".into(), String::new(), Arc::new(Fragile(ear)))
        .unwrap();
    let heard = until_end(&rx);
    assert!(
        matches!(heard.as_slice(), [Heard::End(Some(FfiError::Local { .. }))]),
        "{heard:?}"
    );
    assert!(sub.is_finished());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_home_stream_the_server_keeps_closing_is_reconnecting_not_live() {
    let app = Router::new().route("/api/v1/events", get(chatty));
    let (ear, rx) = Ear::new();
    let _sub = client(&serve(app).await, Some("tok"))
        .home_changes(ear)
        .unwrap();
    let heard: Vec<_> = (0..7)
        .map(|_| rx.recv_timeout(Duration::from_secs(10)).unwrap())
        .collect();
    let changed = || Heard::Event(StreamEvent::Changed);
    // Four `changed`s, the close (`Reconnecting` and one reload, since Home may be stale), then `Live` again.
    let want = [
        changed(),
        changed(),
        changed(),
        changed(),
        Heard::Connection(ConnectionState::Reconnecting),
        changed(),
        Heard::Connection(ConnectionState::Live),
    ];
    assert_eq!(heard, want);
}
