use std::fmt::Write as _;
use std::future::poll_fn;
use std::pin::pin;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::Poll;

use cooee_ffi::client::CooeeClient;
use cooee_ffi::models::{ConnectionState, Server};
use cooee_ffi::stream::{EventListener, Subscription};
use cooee_ffi::{FfiError, StreamEvent};
use cooee_proto::api::Alert;
use tokio::sync::watch;

/// What a stream told the window.
#[derive(Debug)]
pub enum Heard {
    Event(String, Box<StreamEvent>),
    Home,
    Alert(Box<Alert>),
    AlertOver(String),
    NoAlerts,
    Connection(ConnectionState),
    End(Option<FfiError>),
}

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

struct AlertEar(Mutex<Sender<Heard>>);

impl AlertEar {
    fn send(&self, heard: Heard) {
        let tx = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        tx.send(heard).ok();
    }
}

impl EventListener for AlertEar {
    fn on_event(&self, event: StreamEvent) {
        match event {
            StreamEvent::Alert { alert } => self.send(Heard::Alert(Box::new(alert))),
            StreamEvent::AlertOver { tag } => self.send(Heard::AlertOver(tag)),
            _ => {}
        }
    }

    fn on_connection(&self, _: ConnectionState) {}

    fn on_end(&self, error: Option<FfiError>) {
        if let Some(FfiError::Http { status: 404, .. }) = error {
            self.send(Heard::NoAlerts);
        }
    }
}

/// A paired server: its client, its streams and what they heard.
pub struct Link {
    pub client: Arc<CooeeClient>,
    tx: Sender<Heard>,
    pub heard: Receiver<Heard>,
    home: Option<Arc<Subscription>>,
    thread: Option<Arc<Subscription>>,
    alerts: Option<Arc<Subscription>>,
    open: watch::Sender<()>,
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
            alerts: None,
            open: watch::Sender::new(()),
        })
    }

    pub(crate) fn while_open<F: Future>(
        &self,
        work: F,
    ) -> impl Future<Output = Option<F::Output>> + use<F> {
        let mut open = self.open.subscribe();
        async move {
            let mut left = pin!(open.changed());
            let mut work = pin!(work);
            poll_fn(|cx| {
                if left.as_mut().poll(cx).is_ready() {
                    return Poll::Ready(None);
                }
                work.as_mut().poll(cx).map(Some)
            })
            .await
        }
    }

    fn ear(&self, thread: Option<String>) -> Arc<Ear> {
        Arc::new(Ear {
            thread,
            tx: Mutex::new(self.tx.clone()),
        })
    }

    pub(crate) fn watch_home(&mut self) -> Result<(), FfiError> {
        self.home = Some(self.client.home_changes(self.ear(None))?);
        Ok(())
    }

    pub(crate) fn watch_alerts(&mut self) -> Result<(), FfiError> {
        let ear = AlertEar(Mutex::new(self.tx.clone()));
        self.alerts = Some(self.client.alerts(Arc::new(ear))?);
        Ok(())
    }

    pub(crate) fn unwatch_alerts(&mut self) {
        if let Some(old) = self.alerts.take() {
            old.cancel();
        }
    }

    /// Streams thread `id` after `cursor`, ending the stream of the chat shown before.
    pub fn watch(&mut self, id: &str, cursor: &str) -> Result<(), FfiError> {
        self.unwatch();
        let ear = self.ear(Some(id.to_owned()));
        self.thread = Some(self.client.events(id.to_owned(), cursor.to_owned(), ear)?);
        Ok(())
    }

    pub(crate) fn unwatch(&mut self) {
        if let Some(old) = self.thread.take() {
            old.cancel();
        }
    }

    /// Cancels all active SSE streams.
    pub fn stop(&mut self) {
        self.unwatch();
        self.unwatch_alerts();
        if let Some(old) = self.home.take() {
            old.cancel();
        }
    }
}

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
    let bytes = cooee_base::random(12).unwrap_or_else(|_| {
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
