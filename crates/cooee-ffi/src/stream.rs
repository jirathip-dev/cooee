//! A thread's events and the home stream (port of the legacy `Client.events` and `homeChanges`), running on the
//! bridge's runtime and delivered to a Swift [`EventListener`] until the [`Subscription`] is cancelled or dropped.
//!
//! A thread's stream resumes from its last event id (`?since=`, plus `Last-Event-ID` after the first attempt),
//! waits the client's retry between attempts, reports `Reconnecting`/`Offline` as it goes down (a failure or the
//! server closing it cleanly; once per change, not per retry) and `Live` once back, ends after a `reset`, and gives up on a refusal (any non-`2xx` below `500`). A
//! frame that doesn't decode is skipped, its id still taken as the cursor: one bad event never turns into a
//! reconnect that replays it forever.
//!
//! The home stream rides out an outage, a clean close or a passing refusal (`5xx`, `429`, `403`), as the legacy
//! one did, with one `Reconnecting` and one `Changed` as it goes down (Home may be stale) and the server's own
//! `changed` on reconnect; any other event name it sends (a `hello`, a future one) is skipped, as on a thread's
//! stream. It ends on a `401` (this device isn't paired any more), a `404` (no cooee there) or a `Local` error (the
//! request can't be built on this device): retrying those can't help.
//!
//! Either stream ends with `on_end(Some(Local))` if its task panics (a listener that panicked), so the app never
//! takes a dead stream for a live one.

mod gate;
mod link;
mod refusal;

use std::sync::Arc;

use tokio::task::AbortHandle;

use crate::client::{Conn, CooeeClient, Reply, success};
use crate::models::ConnectionState;
use crate::sse::Parser;
use crate::{FfiError, StreamEvent, runtime};
use gate::Gate;
use link::Link;

/// What Swift implements to hear a stream.
#[uniffi::export(with_foreign)]
pub trait EventListener: Send + Sync {
    /// An event, in order.
    fn on_event(&self, event: StreamEvent);
    /// The connection changed.
    fn on_connection(&self, state: ConnectionState);
    /// The stream ended for good: a thread's after a `reset` (`None`) or a refusal, the home stream's after a `401`,
    /// a `404` or a `Local` error; either one's with `Local` if it panicked.
    fn on_end(&self, error: Option<FfiError>);
}

/// A running stream: cancelled by [`Subscription::cancel`] or when dropped.
#[derive(uniffi::Object)]
pub struct Subscription {
    task: AbortHandle,
    gate: Arc<Gate>,
}

#[uniffi::export]
impl Subscription {
    /// Stops the stream without waiting: once it returns no listener call starts (one already running on another
    /// thread may finish; a listener may cancel from inside its own call).
    pub fn cancel(&self) {
        self.gate.close();
        self.task.abort();
    }

    /// Whether it ended (cancelled, reset or refused for good).
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Subscription {
    /// Runs `stream` against `listener` behind a fresh gate, telling the listener it ended if the stream panics.
    fn start<F>(
        listener: Arc<dyn EventListener>,
        stream: impl FnOnce(Arc<dyn EventListener>) -> F,
    ) -> Result<Arc<Self>, FfiError>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let gate = Gate::new(listener);
        let task = runtime::spawn(stream(gate.clone()))?;
        let abort = task.abort_handle();
        let watch = gate.clone();
        runtime::spawn(async move {
            if task.await.is_err_and(|e| e.is_panic()) {
                let why = "the stream stopped: it panicked (a listener call?)".to_owned();
                watch.on_end(Some(FfiError::Local { why }));
                watch.close();
            }
        })?;
        Ok(Arc::new(Self { task: abort, gate }))
    }
}

#[uniffi::export]
impl CooeeClient {
    /// Streams thread `thread_id`'s events after cursor `since` (empty: from now).
    pub fn events(
        &self,
        thread_id: String,
        since: String,
        listener: Arc<dyn EventListener>,
    ) -> Result<Arc<Subscription>, FfiError> {
        let conn = self.conn.clone();
        Subscription::start(listener, |l| thread(conn, thread_id, since, l))
    }

    /// Streams the home stream's `changed` events.
    pub fn home_changes(
        &self,
        listener: Arc<dyn EventListener>,
    ) -> Result<Arc<Subscription>, FfiError> {
        let conn = self.conn.clone();
        Subscription::start(listener, |l| home(conn, l))
    }
}

/// Where a thread stream stands between attempts.
struct Cursor {
    last: String,
    attempt: u32,
    link: Link,
}

async fn thread(conn: Conn, id: String, since: String, l: Arc<dyn EventListener>) {
    let mut at = Cursor {
        last: since,
        attempt: 0,
        link: Link::new(),
    };
    loop {
        at.attempt += 1;
        match attempt(&conn, &id, &mut at, &*l).await {
            Ok(true) => return l.on_end(None),
            Ok(false) => at.link.set(&*l, ConnectionState::Reconnecting),
            Err(e) if !e.retryable() => return l.on_end(Some(e)),
            Err(e) => at.link.set(&*l, down(&e)),
        }
        tokio::time::sleep(conn.retry).await;
    }
}

/// One connection: `Ok(true)` when it ended on a `reset`, `Ok(false)` when the server closed it.
async fn attempt(
    conn: &Conn,
    id: &str,
    at: &mut Cursor,
    l: &dyn EventListener,
) -> Result<bool, FfiError> {
    let path = format!("/threads/{}/events?since={}", escape(id), escape(&at.last));
    let mut request = conn.request(reqwest::Method::GET, &path);
    if at.attempt > 1 {
        request = request.header("last-event-id", &at.last);
    }
    let mut response = open(request).await?;
    at.link.set(l, ConnectionState::Live);
    let mut parser = Parser::new(&at.last);
    while let Some(chunk) = response.chunk().await? {
        for frame in parser.feed(&chunk) {
            at.last.clone_from(&frame.id);
            let Some(event) = frame.event() else {
                continue;
            };
            let reset = event == StreamEvent::Reset;
            l.on_event(event);
            if reset {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Retries until cancelled, or until a refusal [`home_gives_up`] on.
async fn home(conn: Conn, l: Arc<dyn EventListener>) {
    let mut link = Link::new();
    loop {
        let state = match home_attempt(&conn, &*l, &mut link).await {
            Ok(()) => ConnectionState::Reconnecting,
            Err(e) if home_gives_up(&e) => return l.on_end(Some(e)),
            Err(e) => down(&e),
        };
        let was_live = link.is_live();
        link.set(&*l, state);
        if was_live {
            l.on_event(StreamEvent::Changed);
        }
        tokio::time::sleep(conn.retry).await;
    }
}

/// Whether the home stream ends on `e`: a `401` (unpaired), a `404` (not a cooee) or a `Local` error (a request
/// this device can't build), which no retry fixes.
const fn home_gives_up(e: &FfiError) -> bool {
    matches!(
        e,
        FfiError::Http {
            status: 401 | 404,
            ..
        }
    ) || matches!(e, FfiError::Local { .. })
}

/// One connection, reloading Home on each `changed` (by name: its data is only an etag) and skipping any other event.
async fn home_attempt(conn: &Conn, l: &dyn EventListener, link: &mut Link) -> Result<(), FfiError> {
    let mut response = open(conn.request(reqwest::Method::GET, "/events")).await?;
    link.set(l, ConnectionState::Live);
    let mut parser = Parser::new("");
    while let Some(chunk) = response.chunk().await? {
        for frame in parser.feed(&chunk) {
            if frame.event == "changed" {
                l.on_event(StreamEvent::Changed);
            }
        }
    }
    Ok(())
}

/// Sends `request` for a stream, its refusal an error (read from a capped, time-boxed body).
pub(crate) async fn open(request: reqwest::RequestBuilder) -> Result<reqwest::Response, FfiError> {
    let response = request.header("accept", "text/event-stream").send().await?;
    let status = response.status().as_u16();
    if !success(status) {
        let headers = response.headers().clone();
        let body = refusal::body(response, refusal::BUDGET).await;
        return Err(Reply::refusal(status, &headers, &body));
    }
    Ok(response)
}

/// `Offline` when this device has no network, else `Reconnecting`.
const fn down(e: &FfiError) -> ConnectionState {
    if let FfiError::Network { offline: true, .. } = e {
        ConnectionState::Offline
    } else {
        ConnectionState::Reconnecting
    }
}

/// `s` percent-encoded for a path segment or query value (unreserved bytes kept).
fn escape(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_and_id_are_escaped_for_the_url() {
        assert_eq!(escape("t-1_a.b~"), "t-1_a.b~");
        assert_eq!(escape("a b/c?"), "a%20b%2Fc%3F");
    }

    #[test]
    fn the_home_stream_gives_up_only_where_no_retry_helps() {
        let http = |status| FfiError::Http {
            status,
            text: String::new(),
        };
        assert!(home_gives_up(&http(401)) && home_gives_up(&http(404)));
        assert!(home_gives_up(&FfiError::Local { why: String::new() }));
        assert!(
            ![403, 429, 500, 503]
                .iter()
                .any(|s| home_gives_up(&http(*s)))
        );
    }

    #[test]
    fn only_a_missing_network_is_offline() {
        let net = |offline| FfiError::Network {
            why: String::new(),
            offline,
        };
        assert_eq!(down(&net(true)), ConnectionState::Offline);
        assert_eq!(down(&net(false)), ConnectionState::Reconnecting);
    }
}
