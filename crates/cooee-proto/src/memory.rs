//! One note of a persona's memory.

use serde::{Deserialize, Serialize};

/// One note.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Note {
    /// Its short id, shown in the brief; a note kept before #216 gets one on first read.
    #[serde(default)]
    pub id: String,
    /// The note.
    pub text: String,
    /// Who added it: `persona` or `owner`.
    pub by: String,
    /// When, in Unix milliseconds.
    pub at: u64,
}
