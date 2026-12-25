use cooee_proto::memory::{Note, origin};

use super::clock::DeviceClock;

/// One memory note on a persona or the owner.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MemoryNote {
    pub id: String,
    pub text: String,
    pub by: String,
    pub at: u64,
}

impl From<Note> for MemoryNote {
    fn from(n: Note) -> Self {
        Self {
            id: n.id,
            text: n.text,
            by: n.by,
            at: n.at,
        }
    }
}

/// Where a note came from: `You told Chief`, or `From a chat on Monday`.
#[uniffi::export]
#[must_use]
pub fn note_origin(note: &MemoryNote, bot: &str, clock: DeviceClock) -> String {
    origin(&note.by, note.at, bot, clock.into())
}
