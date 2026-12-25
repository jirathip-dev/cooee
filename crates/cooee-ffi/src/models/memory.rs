use cooee_proto::memory::Note;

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
