//! What the client tests share: a fake server on a free port, a client of it, and a listener that records
//! everything a stream told it.
#![allow(dead_code, reason = "each test file uses only some helpers")]

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use cooee_ffi::client::CooeeClient;
use cooee_ffi::models::{ConnectionState, Server};
use cooee_ffi::stream::EventListener;
use cooee_ffi::{FfiError, StreamEvent};

/// Serves `app` on a free port, answering its URL.
pub async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    url
}

/// A client of `url` as a Mac, holding `token`, retrying after 50ms (raised to the 100ms floor).
pub fn client(url: &str, token: Option<&str>) -> Arc<CooeeClient> {
    let server = Server {
        url: url.into(),
        token: token.map(Into::into),
    };
    CooeeClient::new(server, "Mac".into(), 50).unwrap()
}

/// What a stream told its listener, in order, and how it ended.
#[derive(Debug, PartialEq)]
#[allow(clippy::large_enum_variant, reason = "a test's log of what it heard")]
pub enum Heard {
    Event(StreamEvent),
    Connection(ConnectionState),
    End(Option<FfiError>),
}

pub struct Ear(Mutex<Sender<Heard>>);

impl Ear {
    pub fn new() -> (Arc<Self>, Receiver<Heard>) {
        let (tx, rx) = channel();
        (Arc::new(Self(Mutex::new(tx))), rx)
    }

    fn send(&self, heard: Heard) {
        self.0.lock().unwrap().send(heard).ok();
    }
}

impl EventListener for Ear {
    fn on_event(&self, event: StreamEvent) {
        self.send(Heard::Event(event));
    }
    fn on_connection(&self, state: ConnectionState) {
        self.send(Heard::Connection(state));
    }
    fn on_end(&self, error: Option<FfiError>) {
        self.send(Heard::End(error));
    }
}

/// Everything heard until the stream ended.
pub fn until_end(rx: &Receiver<Heard>) -> Vec<Heard> {
    let mut heard = Vec::new();
    while let Ok(h) = rx.recv_timeout(Duration::from_secs(10)) {
        let end = matches!(h, Heard::End(_));
        heard.push(h);
        if end {
            break;
        }
    }
    heard
}

/// The server's marked refusal `text` at `status`.
pub fn refused(status: u16, text: &str) -> FfiError {
    FfiError::Http {
        status,
        text: text.into(),
    }
}
