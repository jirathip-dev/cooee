use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{Effect, reached, rule::settled};
use crate::action::{Action, Kind};

/// A persona's permission mode (#994), what an action no rule matches gets: every one asks, only a risky one, none.
#[expect(missing_docs, reason = "the enum's line names each variant in order")]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Asks {
    All,
    #[default]
    Risky,
    Skip,
}

const NETWORK: [&str; 14] = [
    "curl", "wget", "ssh", "scp", "sftp", "rsync", "nc", "ncat", "telnet", "ftp", "ping", "dig",
    "nslookup", "http",
];

const DELETE: [&str; 5] = ["rm", "rmdir", "unlink", "shred", "trash"];

const ROOT: &str = "sudo";

const GIT_REMOTE: [&str; 5] = ["push", "pull", "fetch", "clone", "ls-remote"];

impl Asks {
    #[must_use]
    pub fn of_policy(policy: Option<&str>) -> Self {
        match policy {
            Some("allow") => Self::Skip,
            Some("ask" | "deny") => Self::All,
            _ => Self::Risky,
        }
    }

    /// The answer to `a`, which no rule matched, in its space `folder`; `deletes` when ACP calls it a delete.
    #[must_use]
    pub fn unmatched(self, a: &Action, folder: &Path, deletes: bool) -> Effect {
        let asks = match self {
            Self::All => true,
            Self::Risky => deletes || risky(a, folder),
            Self::Skip => false,
        };
        if asks { Effect::Ask } else { Effect::Allow }
    }
}

fn risky(a: &Action, folder: &Path) -> bool {
    match a.kind {
        Kind::Read | Kind::Edit | Kind::Search => outside(&a.subject, folder),
        Kind::Fetch => true,
        Kind::Run => {
            let away = a.folder.as_deref().is_some_and(|f| outside(f, folder));
            let hidden = ["$(", "`", "<(", "~"].iter().any(|s| a.subject.contains(s));
            away || hidden
                || reached(&a.subject)
                    .iter()
                    .any(|c| c.contains("://") || command(c, folder))
        }
        Kind::Tool | Kind::Other => false,
    }
}

fn command(line: &str, folder: &Path) -> bool {
    let mut git = false;
    line.split([' ', '>', '<', '&', ';', '|', '(', ')', '{', '}'])
        .any(|w| {
            let program = w.rsplit('/').next().unwrap_or(w);
            let named = program == ROOT || NETWORK.contains(&program) || DELETE.contains(&program);
            let remote = git && GIT_REMOTE.contains(&w);
            git |= program == "git";
            let away = (w.starts_with('/') && w != "/dev/null") || w.contains("..");
            named || remote || (away && outside(w, folder))
        })
}

fn outside(path: &str, folder: &Path) -> bool {
    folder.as_os_str().is_empty() || !settled(&folder.join(path)).starts_with(folder)
}
