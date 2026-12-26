mod alerts;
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
    fn on_event(&self, event: StreamEvent);
    fn on_connection(&self, state: ConnectionState);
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
    /// Stops the stream without waiting: once it returns no listener call starts (one already running on another thread may finish; a listener may cancel from inside its own call).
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

const fn home_gives_up(e: &FfiError) -> bool {
    matches!(
        e,
        FfiError::Http {
            status: 401 | 404,
            ..
        }
    ) || matches!(e, FfiError::Local { .. })
}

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

const fn down(e: &FfiError) -> ConnectionState {
    if let FfiError::Network { offline: true, .. } = e {
        ConnectionState::Offline
    } else {
        ConnectionState::Reconnecting
    }
}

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
