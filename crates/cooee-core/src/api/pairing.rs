//! Pairing's wire types: a typed code, a new device's request and its claim, the paired devices' answer, and the
//! passkeys. A refusal is the plain-text error every route sends; a token only ever travels in `Set-Cookie`.

use serde::{Deserialize, Serialize};

use crate::pairing::Assertion;

/// `POST /pair`: the code `cooee pair` (or the Pair sheet) shows, typed in (non-digits are dropped).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairCode {
    /// The six digits.
    pub code: String,
}

/// What a typed code did. `Paired` sets the device's cookie.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum PairOutcome {
    /// Paired: the cookie is set.
    Paired,
    /// Wrong code: `left` tries this minute.
    Wrong {
        /// Tries left this minute.
        left: usize,
    },
    /// No code is open: run `cooee pair` again.
    Expired,
    /// Too many tries from this address: wait `wait` seconds.
    Limited {
        /// Seconds to wait.
        wait: u64,
    },
}

/// `POST /pair/request`'s answer: the check word the new device shows and the claim it follows the request with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairAsked {
    /// The check word.
    pub word: String,
    /// The claim (also set as the `cooee_claim` cookie).
    pub claim: String,
}

/// A request's claim: `POST /pair/claim` and `POST /pair/cancel`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimRef {
    /// The claim.
    pub claim: String,
}

/// `POST /pair/claim`'s answer (status 200, 202, 403 or 410). `Paired` sets the device's cookie.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ClaimState {
    /// Approved: the cookie is set.
    Paired,
    /// Not answered yet: ask again soon.
    Waiting,
    /// Declined by the named device.
    Declined {
        /// Who said no.
        by: String,
    },
    /// The request ran out: ask again.
    Gone,
}

/// `POST /pair/answer`: a paired device approves (with a passkey) or declines request `id`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairAnswer {
    /// The request's id.
    pub id: String,
    /// Approve.
    pub yes: bool,
    /// The passkey assertion approving needs.
    #[serde(default)]
    pub passkey: Option<Assertion>,
}

/// `POST /passkey/challenge`'s answer: a fresh challenge and the saved passkeys' ids.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Challenge {
    /// The challenge (base64url).
    pub challenge: String,
    /// The saved passkeys' credential ids.
    pub ids: Vec<String>,
}

/// One saved passkey, as `GET /passkeys` lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasskeyRow {
    /// Its credential id.
    pub id: String,
    /// The device that made it.
    pub label: String,
    /// When it was made (Unix ms).
    pub created: u64,
    /// When it was last used (Unix ms; 0: never).
    pub used: u64,
    /// Whether the asking device made it.
    pub mine: bool,
}

/// A passkey's id: `POST /passkeys/remove`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasskeyRef {
    /// Its credential id.
    pub id: String,
}

/// A call that did what it said: cooee's words for it (`approved`, `passkey saved`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    /// What it did.
    pub text: String,
}

impl Said {
    /// `text` said.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }
}
