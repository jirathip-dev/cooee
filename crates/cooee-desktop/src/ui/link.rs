//! The window's link to its server: `cooee-ffi`'s client (the Swift apps' own) and its streams, whose listener
//! hands every event to the window through a channel the window drains each frame.

use std::fmt::Write as _;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use cooee_ffi::client::CooeeClient;
use cooee_ffi::models::{ConnectionState, Server};
use cooee_ffi::stream::{EventListener, Subscription};
use cooee_ffi::{FfiError, StreamEvent};

/// What a stream told the window.
#[derive(Debug)]
pub enum Heard {
    /// Thread `0`'s event.
    Event(String, Box<StreamEvent>),
    /// The home stream: a row may have changed.
    Home,
    Connection(ConnectionState),
    /// A stream ended for good; why, when it was refused.
    End(Option<FfiError>),
}

/// A stream's listener: tags its thread's events and sends them on.
struct Ear {
    thread: Option<String>,
    tx: Mutex<Sender<Heard>>,
}

impl Ear {
    fn send(&self, heard: Heard) {
        self.tx
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send(heard)
            .ok();
    }
}

impl EventListener for Ear {
    fn on_event(&self, event: StreamEvent) {
        match (&self.thread, event) {
            (None, _) => self.send(Heard::Home),
            (Some(id), event) => self.send(Heard::Event(id.clone(), Box::new(event))),
        }
    }

    fn on_connection(&self, state: ConnectionState) {
        self.send(Heard::Connection(state));
    }

    fn on_end(&self, error: Option<FfiError>) {
        self.send(Heard::End(error));
    }
}

/// A paired server: its client, its streams and what they heard.
pub struct Link {
    pub client: Arc<CooeeClient>,
    tx: Sender<Heard>,
    pub heard: Receiver<Heard>,
    home: Option<Arc<Subscription>>,
    thread: Option<Arc<Subscription>>,
}

impl Link {
    /// A client of `server` as a Mac (streams retry every 2 s, as the legacy client did).
    pub fn new(server: Server) -> Result<Self, FfiError> {
        let client = CooeeClient::new(server, "Mac".into(), 2000)?;
        let (tx, heard) = channel();
        Ok(Self {
            client,
            tx,
            heard,
            home: None,
            thread: None,
        })
    }

    fn ear(&self, thread: Option<String>) -> Arc<Ear> {
        Arc::new(Ear {
            thread,
            tx: Mutex::new(self.tx.clone()),
        })
    }

    /// Streams Home's changes.
    pub(crate) fn watch_home(&mut self) -> Result<(), FfiError> {
        self.home = Some(self.client.home_changes(self.ear(None))?);
        Ok(())
    }

    /// Streams thread `id` after `cursor`, ending the stream of the chat shown before.
    pub fn watch(&mut self, id: &str, cursor: &str) -> Result<(), FfiError> {
        self.unwatch();
        let ear = self.ear(Some(id.to_owned()));
        self.thread = Some(self.client.events(id.to_owned(), cursor.to_owned(), ear)?);
        Ok(())
    }

    /// Cancels the active thread event stream, if any.
    pub(crate) fn unwatch(&mut self) {
        if let Some(old) = self.thread.take() {
            old.cancel();
        }
    }

    /// Cancels all active SSE streams (thread and home).
    pub fn stop(&mut self) {
        self.unwatch();
        if let Some(old) = self.home.take() {
            old.cancel();
        }
    }
}

/// `id` escaped for a path segment.
#[must_use]
pub(crate) fn segment(id: &str) -> String {
    id.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// A fresh key for a send (`random_id`).
#[must_use]
pub fn random_id() -> String {
    let bytes = cooee_core::random(12).unwrap_or_else(|_| {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        nanos.as_nanos().to_le_bytes().to_vec()
    });
    bytes.iter().fold(String::new(), |mut hex, b| {
        write!(hex, "{b:02x}").ok();
        hex
    })
}
