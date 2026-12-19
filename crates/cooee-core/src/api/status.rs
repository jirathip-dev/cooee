//! The server's own state: `/api/v1/health` (is it up) and `/api/v1/status` (the heartbeat a client polls).

use serde::{Deserialize, Serialize};

/// `GET /api/v1/health`: it answers, and which cooee it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Health {
    /// Always `true` when it answers.
    pub ok: bool,
    /// The server's version.
    pub version: String,
}

/// `GET /api/v1/status`: the heartbeat, open to any client of this cooee's names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    /// Always `true` when it answers.
    pub ok: bool,
    /// The server's version.
    pub version: String,
    /// When this server started (Unix ms): a change means it restarted.
    pub started: u64,
    /// The server's clock now (Unix ms).
    pub now: u64,
    /// Whether the asking device is paired.
    pub paired: bool,
    /// When the server last crashed (Unix ms; 0: never logged).
    pub crashed: u64,
}
