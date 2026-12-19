use serde::Deserialize;

/// `[fresh]`: when a persona's chat starts a fresh session with a summary carried over (#1270).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Fresh {
    /// The session's context use, in percent of its window, past which the next message starts fresh (default 85).
    pub context_pct: u64,
    /// The owner's first message after this many hours of no messages starts fresh (default 6).
    pub quiet_hours: u64,
}

impl Default for Fresh {
    fn default() -> Self {
        Self {
            context_pct: 85,
            quiet_hours: 6,
        }
    }
}
