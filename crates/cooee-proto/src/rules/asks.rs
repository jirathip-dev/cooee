use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{
    Effect, commands, hidden,
    programs::{base, fills_in, programs},
    reached,
    rule::outside,
    strays,
};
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

const VERBS: [(&str, &[&str]); 13] = [
    (
        "git",
        &[
            "push",
            "pull",
            "fetch",
            "clone",
            "ls-remote",
            "clean",
            "--hard",
        ],
    ),
    ("find", &["-delete"]),
    ("npm", &["publish", "unpublish"]),
    ("pnpm", &["publish"]),
    ("yarn", &["publish"]),
    ("bun", &["publish"]),
    ("cargo", &["publish", "yank"]),
    ("docker", &["push"]),
    ("uv", &["publish"]),
    ("poetry", &["publish"]),
    ("gem", &["push"]),
    ("terraform", &["apply", "destroy"]),
    ("tofu", &["apply", "destroy"]),
];

const REACHES_OUT: [&str; 18] = [
    "gh",
    "glab",
    "twine",
    "aws",
    "gcloud",
    "kubectl",
    "vercel",
    "netlify",
    "wrangler",
    "heroku",
    "flyctl",
    "firebase",
    "crontab",
    "cooee",
    "shed",
    "osascript",
    "launchctl",
    "security",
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
            let unseen = hidden(&a.subject) || tilde(&a.subject) || fills_in(&a.subject);
            folder.as_os_str().is_empty()
                || away
                || unseen
                || strays(&a.subject, folder)
                || commands(&a.subject).iter().any(|c| goes_home(c))
                || programs(&a.subject)
                    .iter()
                    .any(|p| REACHES_OUT.contains(&p.as_str()))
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
    line.split([' ', '>', '<', '&', ';', '|', '(', ')', '{', '}', '='])
        .any(risky)
}

fn tilde(line: &str) -> bool {
    let starts = |before: Option<char>| {
        before.is_none_or(|c| c.is_whitespace() || "'\"=:(<>|&;{,`".contains(c))
    };
    line.match_indices('~')
        .any(|(at, _)| starts(line.get(..at).and_then(|l| l.chars().next_back())))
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
