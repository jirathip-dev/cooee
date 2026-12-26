use std::sync::Arc;

use super::{EventListener, Link, Subscription, down, home_gives_up, open};
use crate::client::{Conn, CooeeClient};
use crate::models::ConnectionState;
use crate::sse::Parser;
use crate::{FfiError, StreamEvent};

#[uniffi::export]
impl CooeeClient {
    /// Streams this Mac's notifications (`alert` events, and `alert-over` once a card needs no answer), and after a dropped connection the ones it missed. It ends with a 404 on a server that has none.
    pub fn alerts(&self, listener: Arc<dyn EventListener>) -> Result<Arc<Subscription>, FfiError> {
        let conn = self.conn.clone();
        Subscription::start(listener, |l| alerts(conn, l))
    }
}

async fn alerts(conn: Conn, l: Arc<dyn EventListener>) {
    let (mut link, mut last) = (Link::new(), String::new());
    loop {
        let state = match attempt(&conn, &*l, &mut link, &mut last).await {
            Ok(()) => ConnectionState::Reconnecting,
            Err(e) if home_gives_up(&e) => return l.on_end(Some(e)),
            Err(e) => down(&e),
        };
        link.set(&*l, state);
        tokio::time::sleep(conn.retry).await;
    }
}

async fn attempt(
    conn: &Conn,
    l: &dyn EventListener,
    link: &mut Link,
    last: &mut String,
) -> Result<(), FfiError> {
    let mut request = conn.request(reqwest::Method::GET, "/notifications/events");
    if !last.is_empty() {
        request = request.header("last-event-id", last.as_str());
    }
    let mut response = open(request).await?;
    link.set(l, ConnectionState::Live);
    let mut parser = Parser::new(last);
    while let Some(chunk) = response.chunk().await? {
        for frame in parser.feed(&chunk) {
            last.clone_from(&frame.id);
            if let Some(event @ (StreamEvent::Alert { .. } | StreamEvent::AlertOver { .. })) =
                frame.event()
            {
                l.on_event(event);
            }
        }
    }
    Ok(())
}
