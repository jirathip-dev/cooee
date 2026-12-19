#![doc = "A persona's one chat (#996, #1269)."]
use std::{io, path::Path, path::PathBuf};

use super::{Agent, patched};

impl Agent {
    /// The folder its chats work in; none: each chat's own.
    #[must_use]
    pub fn work_folder(&self) -> Option<PathBuf> {
        (!matches!(self.folder.as_str(), "" | "scratch")).then(|| PathBuf::from(&self.folder))
    }

    /// Where its one chat works (#996): its folder, else the home folder.
    #[must_use]
    pub fn main_folder(&self) -> PathBuf {
        self.work_folder()
            .or_else(|| crate::env_var("HOME").map(PathBuf::from))
            .unwrap_or_default()
    }
}

/// Makes thread `thread` agent `id`'s main chat, changing no other key; errors on an unknown id or a failed write.
#[expect(clippy::missing_errors_doc, reason = "one doc line names the error")]
pub fn set_main(config: &Path, data: &Path, id: &str, thread: &str) -> io::Result<Agent> {
    patched(config, data, id, |old| Agent {
        main: thread.to_owned(),
        ..old
    })
}
