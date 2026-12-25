use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{Effect, commands, hidden, reached, rule::outside, strays};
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

const VERBS: [(&str, &[&str]); 8] = [
    ("git", &["push", "pull", "fetch", "clone", "ls-remote"]),
    ("find", &["-delete"]),
    ("npm", &["publish", "unpublish"]),
    ("pnpm", &["publish"]),
    ("yarn", &["publish"]),
    ("bun", &["publish"]),
    ("cargo", &["publish", "yank"]),
    ("docker", &["push"]),
];

const REACHES_OUT: [&str; 12] = [
    "gh",
    "glab",
    "twine",
    "aws",
    "gcloud",
    "kubectl",
    "vercel",
    "cooee",
    "shed",
    "osascript",
    "launchctl",
    "security",
];

const WRAPPERS: [&str; 9] = [
    "env", "nohup", "time", "xargs", "exec", "command", "nice", "timeout", "-exec",
];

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
            let unseen = hidden(&a.subject) || a.subject.contains('~');
            folder.as_os_str().is_empty()
                || away
                || unseen
                || strays(&a.subject, folder)
                || commands(&a.subject)
                    .iter()
                    .any(|c| goes_home(c) || fills_in(c))
                || reached(&a.subject)
                    .iter()
                    .any(|c| c.contains("://") || command(c, folder))
        }
        Kind::Tool | Kind::Other => false,
    }
}

fn command(line: &str, folder: &Path) -> bool {
    let mut verbs: &[&str] = &[];
    let risky = |w: &str| {
        let program = base(w);
        let named = program == ROOT || NETWORK.contains(&program) || DELETE.contains(&program);
        let acts = verbs.contains(&w);
        if let Some((_, does)) = VERBS.iter().find(|(p, _)| *p == program) {
            verbs = does;
        }
        let away = (w.starts_with('/') && w != "/dev/null") || w.contains("..");
        named || acts || (away && outside(w, folder))
    };
    REACHES_OUT.contains(&program(line))
        || line
            .split([' ', '>', '<', '&', ';', '|', '(', ')', '{', '}', '='])
            .any(risky)
}

fn base(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn program(line: &str) -> &str {
    let before = |w: &&str| {
        let sets = w.contains('=') || w.starts_with(|c: char| c == '-' || c.is_ascii_digit());
        sets || WRAPPERS.contains(&base(w))
    };
    base(line.split(' ').find(|w| !before(w)).unwrap_or_default())
}

fn fills_in(line: &str) -> bool {
    let name =
        |rest: &str| rest.starts_with(|c: char| c == '_' || c == '{' || c.is_ascii_alphabetic());
    !matches!(program(line), "echo" | "printf") && line.split('$').skip(1).any(name)
}

fn goes_home(command: &str) -> bool {
    let word = |w: &str| {
        w.trim_matches(['\'', '"', '(', ')', '{', '}', ' '])
            .to_owned()
    };
    let words: Vec<String> = command
        .split(' ')
        .map(word)
        .filter(|w| !w.is_empty())
        .collect();
    let cd = words
        .iter()
        .position(|w| matches!(w.as_str(), "cd" | "pushd" | "popd"));
    cd.is_some_and(|at| {
        let to = words.get(at + 1).map(String::as_str);
        matches!(to, None | Some("-" | "--"))
    })
}
