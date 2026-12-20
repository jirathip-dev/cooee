//! Shed Terminal calls and live SSE screen watching on [`CooeeClient`].

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use cooee_core::api::{
    Empty, TerminalInput, TerminalKeys, TerminalNamed, TerminalResize, TerminalScreen,
    TerminalShell, TerminalUpdate, codec,
};
use cooee_core::pairing::Assertion;
use tokio::task::AbortHandle;

use super::{Conn, CooeeClient, Reply, safe_path, success};
use crate::models::{TerminalScreenInfo, TerminalShellInfo, TerminalUpdateInfo};
use crate::sse::Parser;
use crate::{FfiError, runtime};

/// What Swift implements to receive live terminal screen updates.
#[uniffi::export(with_foreign)]
pub trait TerminalListener: Send + Sync {
    fn on_update(&self, update: TerminalUpdateInfo);
    fn on_closed(&self, error: Option<FfiError>);
}

/// A live terminal watch stream; cancelled by [`TerminalSubscription::cancel`] or on drop.
#[derive(uniffi::Object)]
pub struct TerminalSubscription {
    task: AbortHandle,
    closed: Arc<AtomicBool>,
}

#[uniffi::export]
impl TerminalSubscription {
    pub fn cancel(&self) {
        self.closed.store(true, Ordering::SeqCst);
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

async fn pump_terminal(
    conn: Conn,
    path: String,
    listener: Arc<dyn TerminalListener>,
    closed: Arc<AtomicBool>,
) {
    let err = read_terminal(conn, path, &listener, &closed).await;
    if !closed.swap(true, Ordering::SeqCst) {
        listener.on_closed(err);
    }
}

async fn read_terminal(
    conn: Conn,
    path: String,
    listener: &Arc<dyn TerminalListener>,
    closed: &Arc<AtomicBool>,
) -> Option<FfiError> {
    let mut response = match conn.request(reqwest::Method::GET, &path).send().await {
        Ok(r) => r,
        Err(e) => return Some(FfiError::from(e)),
    };
    let status = response.status().as_u16();
    if !success(status) {
        let headers = response.headers().clone();
        let body = response.bytes().await.unwrap_or_default();
        return Some(Reply::refusal(status, &headers, &body));
    }
    let mut parser = Parser::new("");
    while let Ok(Some(chunk)) = response.chunk().await {
        if closed.load(Ordering::SeqCst) {
            return None;
        }
        for frame in parser.feed(&chunk) {
            match decode_frame(&frame.event, &frame.data) {
                Some(Frame::Update(update)) if !closed.load(Ordering::SeqCst) => {
                    listener.on_update(update);
                }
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
    None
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
        let closed = Arc::new(AtomicBool::new(false));
        let task = runtime::spawn(pump_terminal(conn, path, listener, Arc::clone(&closed)))?;
        Ok(Arc::new(TerminalSubscription {
            task: task.abort_handle(),
            closed,
        }))
    }
}
