use serde::{Deserialize, Serialize};

/// A new device's request as it stands, read without collecting it: `until` is in Unix milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(missing_docs, reason = "each variant names a state")]
pub enum Peek {
    Waiting { word: String, until: u64 },
    Approved { by: String },
    Declined { by: String },
    Gone,
}

/// An open request as paired devices see it: its id, check word, what asks and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asking {
    /// The first 8 hex digits of its claim's hash.
    pub id: String,
    /// The check word the new device shows.
    pub word: String,
    /// What the new device is, from its user agent.
    pub label: String,
    /// When it asked, in Unix milliseconds.
    pub at: u64,
}
