//! A persona's permission mode (#994): what an action no rule matches gets, and which actions count as risky.

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Effect, commands};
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
            away || hidden || commands(&a.subject).iter().any(|c| command(c, folder))
        }
        Kind::Tool | Kind::Other => false,
    }
}

fn command(line: &str, folder: &Path) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    let lead = words
        .iter()
        .position(|w| !w.contains('=') && !["sudo", "env", "command", "exec"].contains(w));
    let rest = lead.and_then(|i| words.get(i..)).unwrap_or_default();
    let program = rest.first().map(|p| p.rsplit('/').next().unwrap_or(p));
    let remote = program == Some("git") && rest.iter().any(|w| GIT_REMOTE.contains(w));
    let named = program.is_some_and(|p| NETWORK.contains(&p) || DELETE.contains(&p));
    let paths = words
        .iter()
        .map(|w| w.trim_start_matches(['>', '<', '&', '0', '1', '2']));
    let away = paths
        .filter(|w| (w.starts_with('/') && *w != "/dev/null") || w.contains(".."))
        .any(|w| outside(w, folder));
    words.first() == Some(&"sudo") || remote || named || away || line.contains("://")
}

fn outside(path: &str, folder: &Path) -> bool {
    if folder.as_os_str().is_empty() {
        return true;
    }
    let mut at = PathBuf::new();
    for c in folder.join(path).components() {
        match c {
            Component::ParentDir => {
                at.pop();
            }
            Component::CurDir => {}
            c => at.push(c),
        }
    }
    !at.starts_with(folder)
}
