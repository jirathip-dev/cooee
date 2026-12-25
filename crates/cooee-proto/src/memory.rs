use serde::{Deserialize, Serialize};

use crate::Clock;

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

/// Where a note `by` someone came from: `You told Chief`, or `From a chat on Monday`.
#[must_use]
pub fn origin(by: &str, at: u64, bot: &str, clock: Clock) -> String {
    match (by, at) {
        ("owner", _) => format!("You told {bot}"),
        (_, 0) => "From a chat".to_owned(),
        _ => format!("From a chat {}", clock.on(at)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_says_who_it_came_from_and_when_a_chat_gave_it() {
        let clock = Clock {
            now_ms: 1_798_192_800_000,
            offset_min: 0,
        };
        let monday = clock.now_ms - 4 * 86_400_000;
        let from = |by, at| origin(by, at, "Chief", clock);
        assert_eq!(from("owner", monday), "You told Chief");
        assert_eq!(from("persona", monday), "From a chat on Monday");
        assert_eq!(from("persona", 0), "From a chat");
    }
}
