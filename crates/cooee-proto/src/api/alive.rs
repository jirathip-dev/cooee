//! What a chat shows besides its items while it lives (`GET /api/v1/threads/{id}/alive`): the working row, the
//! one-shot toast and its haptic, the turn's state row, the reactions' tallies and the composer's skills (legacy
//! chat screen's `alive` and `pill` data, typed; the app draws them natively).

use serde::{Deserialize, Serialize};

/// The working row: the live phrase, since the owner's last message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    /// What the agent is doing (`Running cargo test`), else `Thinking…`.
    pub phrase: String,
    /// When the owner's last message was sent, in Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
}

/// A toast's haptic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Haptic {
    /// A send, a reaction.
    Light,
    /// An answered card.
    Success,
    /// A setup chat's persona hatched: its first reply.
    Heavy,
    /// A failed turn.
    Warning,
}

/// A one-shot toast, shown once per `id` (`feel-s4`: the send of item 4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feel {
    /// Its key: a client shows each once.
    pub id: String,
    /// What it says.
    pub title: String,
    /// The haptic it plays.
    pub haptic: Haptic,
}

/// The turn's state when it is not running: not connected, failed, limited or ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateRow {
    /// `Not connected`, `Failed · <note>`, `Limited` or `Ended`.
    pub title: String,
    /// The state's reason (none for a failure: it is in the title).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// A failure: bad news, with a warning haptic.
    #[serde(default)]
    pub failed: bool,
}

/// One emoji's reactions on a run of items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tally {
    /// The emoji.
    pub emoji: String,
    /// How many reacted with it.
    pub count: u32,
    /// Whether the owner is one of them.
    #[serde(default)]
    pub mine: bool,
}

/// What a chat shows besides its items.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alive {
    /// The working row, while a turn runs or its text streams.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Activity>,
    /// The toast the newest item plays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feel: Option<Feel>,
    /// The turn's state row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<StateRow>,
    /// The persona's skills the composer's + menu offers.
    #[serde(default)]
    pub skills: Vec<String>,
}
