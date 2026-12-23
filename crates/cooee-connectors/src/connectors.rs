//! The reviewed connector catalogue (`connectors/*.toml`, #497) and its sign-in half (OAuth with PKCE, metadata
//! discovery), plus the runtime that signs accounts in, keeps their tokens in the keychain and calls their servers
//! through an injected [`Net`] (the server supplies the real one).

mod accounts;
mod builtin;
mod calls;
mod credential;
mod discover;
mod entry;
mod list;
mod net;
mod oauth;
mod rpc;
mod signin;
#[cfg(test)]
mod tests;
mod tokens;
mod upstream;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

pub use calls::{Allowed, Decision, Permit, Raise, decide, offered, tools};
pub use entry::*;
pub use net::{Net, Reply, Stream};
pub use oauth::*;
pub use rpc::Call;
pub use tokens::{KEYCHAIN, Vault};

const TEN_MINUTES: u64 = 600_000;
const EARLY: u64 = 60_000;
/// How long an upstream session no call used is kept open for its thread.
const IDLE: u64 = 3 * TEN_MINUTES;

/// An open upstream session and when a call last used it (Unix ms).
type Held = (Arc<upstream::Session>, u64);

/// The connectors' runtime: their accounts (`connectors.json`, never a token), their keychain items, the sign-ins
/// under way, the write calls the owner allowed and the open upstream sessions.
pub struct Connectors {
    data: PathBuf,
    vault: Vault,
    net: Arc<dyn Net>,
    file: Mutex<()>,
    flows: Mutex<Vec<signin::Flow>>,
    refreshing: Mutex<()>,
    sessions: Mutex<HashMap<(String, String), Held>>,
    permits: calls::Permits,
    answer_wait: Duration,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Connectors {
    /// The connectors of data folder `data`, keeping tokens in `vault` and calling out through `net`.
    #[must_use]
    pub fn new(data: &Path, vault: Vault, net: Arc<dyn Net>) -> Self {
        Self {
            data: data.to_owned(),
            vault,
            net,
            file: Mutex::new(()),
            flows: Mutex::new(Vec::new()),
            refreshing: Mutex::new(()),
            sessions: Mutex::default(),
            permits: calls::Permits::default(),
            answer_wait: Duration::from_millis(TEN_MINUTES),
        }
    }

    /// The same, an SSE server's answer waited for `wait` at most (10 minutes unless set).
    #[must_use]
    pub const fn with_answer_wait(mut self, wait: Duration) -> Self {
        self.answer_wait = wait;
        self
    }
}
