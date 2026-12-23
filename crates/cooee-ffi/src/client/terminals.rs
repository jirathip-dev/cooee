//! Shed Terminal calls and live SSE screen watching on [`CooeeClient`].

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use cooee_proto::api::{
    Empty, TerminalInput, TerminalKeys, TerminalNamed, TerminalResize, TerminalScreen,
    TerminalShell, TerminalUpdate, codec,
};
use cooee_proto::pairing::Assertion;
use tokio::task::AbortHandle;

use super::{Conn, CooeeClient, safe_path};
use crate::models::{TerminalScreenInfo, TerminalShellInfo, TerminalUpdateInfo};
use crate::sse::Parser;
use crate::{FfiError, runtime, stream};

/// What Swift implements to receive live terminal screen updates.
#[uniffi::export(with_foreign)]
pub trait TerminalListener: Send + Sync {
    fn on_update(&self, update: TerminalUpdateInfo);
    fn on_closed(&self, error: Option<FfiError>);
}

/// Cancel gate around a Swift [`TerminalListener`], running callbacks via [`runtime::blocking`]
/// so a blocking listener never stalls the Tokio workers and `on_closed` runs at most once.
struct TerminalGate {
    inner: Arc<dyn TerminalListener>,
    closed: AtomicBool,
}

impl TerminalGate {
    fn new(inner: Arc<dyn TerminalListener>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            closed: AtomicBool::new(false),
        })
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    fn on_update(&self, update: TerminalUpdateInfo) {
        if !self.is_closed() {
            runtime::blocking(|| self.inner.on_update(update));
        }
    }

    fn on_closed(&self, error: Option<FfiError>) {
        if !self.closed.swap(true, Ordering::SeqCst) {
            runtime::blocking(|| self.inner.on_closed(error));
        }
    }
}

/// A live terminal watch stream; cancelled by [`TerminalSubscription::cancel`] or on drop.
#[derive(uniffi::Object)]
pub struct TerminalSubscription {
    task: AbortHandle,
    gate: Arc<TerminalGate>,
}

#[uniffi::export]
impl TerminalSubscription {
    pub fn cancel(&self) {
        self.gate.close();
        self.task.abort();
    }
}

impl Drop for TerminalSubscription {
    fn drop(&mut self) {
        self.cancel();
    }
}

enum Frame {
    Update(TerminalUpdateInfo),
    Closed,
    Locked,
}

fn decode_frame(name: &str, data: &str) -> Option<Frame> {
    match name {
        "screen" => codec::decode::<TerminalUpdate>(data.as_bytes())
            .ok()
            .map(|u| Frame::Update(u.into())),
        "locked" => Some(Frame::Locked),
        "closed" => Some(Frame::Closed),
        _ => None,
    }
}

async fn pump_terminal(conn: Conn, path: String, gate: Arc<TerminalGate>) {
    let err = read_terminal(conn, path, &gate).await;
    gate.on_closed(err);
}

async fn read_terminal(conn: Conn, path: String, gate: &TerminalGate) -> Option<FfiError> {
    let mut response = match stream::open(conn.request(reqwest::Method::GET, &path)).await {
        Ok(r) => r,
        Err(e) => return Some(e),
    };
    let mut parser = Parser::new("");
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => return None,
            Err(e) => return Some(FfiError::from(e)),
        };
        if gate.is_closed() {
            return None;
        }
        for frame in parser.feed(&chunk) {
            match decode_frame(&frame.event, &frame.data) {
                Some(Frame::Update(update)) => gate.on_update(update),
                Some(Frame::Locked) => {
                    return Some(FfiError::Http {
                        status: 403,
                        text: "Unlock with the passkey first.".to_owned(),
                    });
                }
                Some(Frame::Closed) => return None,
                _ => {}
            }
        }
    }
}

#[uniffi::export]
impl CooeeClient {
    /// `POST /terminals/unlock`: verifies a passkey assertion to unlock Shed Terminal for this device.
    pub async fn unlock_terminal(&self, assertion: Assertion) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            conn.post("/terminals/unlock", &assertion).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `GET /terminals`: lists running shed terminals (owner shells first, agents read-only).
    pub async fn terminals(&self) -> Result<Vec<TerminalShellInfo>, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let list: Vec<TerminalShell> = conn.get("/terminals").await?.ok()?.decode()?;
            Ok(list.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// `POST /terminals/shell`: starts a new owner shell and returns its name.
    pub async fn new_shell(&self) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let named: TerminalNamed = conn
                .post("/terminals/shell", &Empty {})
                .await?
                .ok()?
                .decode()?;
            Ok(named.terminal)
        })
        .await
    }

    /// `POST /terminals/{name}/input`: types text into an owner shell.
    pub async fn terminal_input(&self, name: String, text: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/terminals", &name, "/input")?;
        runtime::run(async move {
            conn.post(&path, &TerminalInput { text }).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /terminals/{name}/keys`: presses named keys in an owner shell.
    pub async fn terminal_keys(&self, name: String, keys: Vec<String>) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/terminals", &name, "/keys")?;
        runtime::run(async move {
            conn.post(&path, &TerminalKeys { keys }).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /terminals/{name}/resize`: resizes an owner shell to `cols` x `rows`.
    pub async fn terminal_resize(
        &self,
        name: String,
        cols: u16,
        rows: u16,
    ) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/terminals", &name, "/resize")?;
        runtime::run(async move {
            conn.post(&path, &TerminalResize { cols, rows })
                .await?
                .ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /terminals/{name}/close`: closes an owner shell.
    pub async fn terminal_close(&self, name: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/terminals", &name, "/close")?;
        runtime::run(async move {
            conn.post(&path, &Empty {}).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `GET /terminals/{name}/screen`: reads a plain screen snapshot.
    pub async fn terminal_screen(&self, name: String) -> Result<TerminalScreenInfo, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/terminals", &name, "/screen")?;
        runtime::run(async move {
            let screen: TerminalScreen = conn.get(&path).await?.ok()?.decode()?;
            Ok(screen.into())
        })
        .await
    }

    /// `GET /terminals/{name}/watch`: streams live screen updates until closed or cancelled.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "UniFFI hands an exported function owned values"
    )]
    pub fn watch_terminal(
        &self,
        name: String,
        listener: Arc<dyn TerminalListener>,
    ) -> Result<Arc<TerminalSubscription>, FfiError> {
        let path = safe_path("/terminals", &name, "/watch")?;
        let conn = self.conn.clone();
        let gate = TerminalGate::new(listener);
        let task = runtime::spawn(pump_terminal(conn, path, Arc::clone(&gate)))?;
        let abort = task.abort_handle();
        let watch = Arc::clone(&gate);
        runtime::spawn(async move {
            if task.await.is_err_and(|e| e.is_panic()) {
                let why = "the terminal stream stopped: it panicked (a listener call?)".to_owned();
                watch.on_closed(Some(FfiError::Local { why }));
                watch.close();
            }
        })?;
        Ok(Arc::new(TerminalSubscription { task: abort, gate }))
    }
}
