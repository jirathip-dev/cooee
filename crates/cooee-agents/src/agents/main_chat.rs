#![doc = "A persona's one chat (#996, #1269)."]
use std::{io, path::Path};

use super::{Agent, patched};

/// Makes thread `thread` agent `id`'s main chat, changing no other key; errors on an unknown id or a failed write.
#[expect(clippy::missing_errors_doc, reason = "one doc line names the error")]
pub fn set_main(config: &Path, data: &Path, id: &str, thread: &str) -> io::Result<Agent> {
    patched(config, data, id, |old| Agent {
        main: thread.to_owned(),
        ..old
    })
}
