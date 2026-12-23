use serde::{Deserialize, Serialize};

/// A message queued during a turn.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Queued {
    /// The text.
    pub text: String,
    /// The page's id for the send: the item it becomes keeps it.
    pub random_id: String,
    /// Its files' stored names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The routine that sent it (#75).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine: Option<crate::routines::Mark>,
    /// How it was sent (#663).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<crate::Via>,
    /// The approval it denies (#351): once sent it shows under that card, not as a message of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denied: Option<u64>,
    /// The card reply it answers (#776): once sent it shows under that reply, not as a message of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acted: Option<u64>,
    /// Retired (#1269): the topic it was sent from; read and ignored.
    #[serde(default, skip_serializing)]
    pub from: crate::Retired,
}
