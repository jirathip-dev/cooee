//! One server's client (port of the legacy `Client` + its `Pairing` endpoints): every request names this device
//! (`Cooee-Device`), carries the `cooee` cookie once paired, never follows a redirect, and reads a refusal's own
//! words only when the server marked them (`cooee-error: 1`).

mod conn;
mod connectors;
mod personas;
mod rules;
mod settings;
mod surfaces;
mod terminals;
mod threads;
mod typed;
mod voice;

pub use terminals::{TerminalListener, TerminalSubscription};
pub use threads::Attachment;

pub(crate) use conn::{Conn, Reply, success};

use std::sync::Arc;

use cooee_proto::api::{self, ClaimRef, Health, PairAsked, PairCode, Said, Status};

use crate::models::{ClaimResult, PairResult, Server};
use crate::{FfiError, runtime};

/// Validates a single URL path segment (ASCII letters, digits, `-`, `_`, `.`; never empty or leading `.`).
pub(crate) fn safe_path(prefix: &str, segment: &str, suffix: &str) -> Result<String, FfiError> {
    let fits = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    if segment.is_empty() || segment.starts_with('.') || !segment.chars().all(fits) {
        return Err(FfiError::BadUrl {
            url: format!("{prefix}/{segment}{suffix}"),
        });
    }
    Ok(format!("{prefix}/{segment}{suffix}"))
}

/// A client of one cooee server.
#[derive(uniffi::Object)]
pub struct CooeeClient {
    pub(crate) conn: Conn,
}

#[uniffi::export]
impl CooeeClient {
    /// A client of `server`, sending `device` (`iPhone`, `iPad`, `Mac`) as its kind and waiting `retry_ms` between
    /// a stream's reconnects (the legacy client waited 2000).
    #[allow(
        clippy::needless_pass_by_value,
        reason = "UniFFI hands an exported function owned values"
    )]
    #[uniffi::constructor]
    pub fn new(server: Server, device: String, retry_ms: u64) -> Result<Arc<Self>, FfiError> {
        Ok(Arc::new(Self {
            conn: Conn::new(&server, device, retry_ms)?,
        }))
    }

    /// The server and the token now held (a pairing call sets it).
    #[must_use]
    pub fn server(&self) -> Server {
        self.conn.server()
    }

    /// Replaces the token (a sign-in elsewhere, a forget).
    pub fn set_token(&self, token: Option<String>) {
        self.conn.set_token(token);
    }

    /// `GET /health`: whether it answers and which cooee it is.
    pub async fn health(&self) -> Result<Health, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move { conn.get("/health").await?.ok()?.decode() }).await
    }

    /// `GET /status`: the heartbeat (its `started` changes when the server restarted).
    pub async fn status(&self) -> Result<Status, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move { conn.get("/status").await?.ok()?.decode() }).await
    }

    /// `POST /pair` with a typed code (non-digits are dropped); keeps the token when it paired (a `Paired` without
    /// a `cooee` cookie is an error, and the token held stays). The token is kept the moment the answer is read,
    /// even if Swift cancels just after: the server already paired and the one-shot code is spent. A call cancelled
    /// before it answers keeps nothing.
    pub async fn pair(&self, code: String) -> Result<PairResult, FfiError> {
        let conn = self.conn.clone();
        let (outcome, token) = runtime::run(async move {
            let code: String = code.chars().filter(char::is_ascii_digit).collect();
            let reply = conn.post("/pair", &PairCode { code }).await?.typed()?;
            let outcome: api::PairOutcome = reply.decode()?;
            let token = (outcome == api::PairOutcome::Paired)
                .then(|| reply.paired_token())
                .transpose()?;
            conn.keep(token.as_ref());
            Ok((outcome, token))
        })
        .await?;
        Ok(PairResult::new(&outcome, token))
    }

    /// `POST /pair/request`: asks a paired device to let this one in; shows the check word, then polls the claim.
    pub async fn pair_request(&self) -> Result<PairAsked, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move { conn.post("/pair/request", &()).await?.ok()?.decode() }).await
    }

    /// `POST /pair/claim`: whether the request was answered; keeps the token when it paired, as [`Self::pair`] does.
    pub async fn pair_claim(&self, claim: String) -> Result<ClaimResult, FfiError> {
        let conn = self.conn.clone();
        let (state, token) = runtime::run(async move {
            let reply = conn
                .post("/pair/claim", &ClaimRef { claim })
                .await?
                .typed()?;
            let state: api::ClaimState = reply.decode()?;
            let token = (state == api::ClaimState::Paired)
                .then(|| reply.paired_token())
                .transpose()?;
            conn.keep(token.as_ref());
            Ok((state, token))
        })
        .await?;
        Ok(ClaimResult::new(state, token))
    }

    /// `POST /pair/cancel`: drops the request; answers what the server said.
    pub async fn pair_cancel(&self, claim: String) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let said: Said = conn
                .post("/pair/cancel", &ClaimRef { claim })
                .await?
                .ok()?
                .decode()?;
            Ok(said.text)
        })
        .await
    }
}
