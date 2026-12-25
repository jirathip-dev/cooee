use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{
    Effect,
    fills::fills_in,
    programs::{Acts, base},
    reach::{hides, parts, reached_in},
    rule::outside,
    script::{Script, script},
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

const NETWORK: [&str; 18] = [
    "https", "xh", "aria2c", "socat", "curl", "wget", "ssh", "scp", "sftp", "rsync", "nc", "ncat",
    "telnet", "ftp", "ping", "dig", "nslookup", "http",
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
            "--global",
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

const REACHES_OUT: [&str; 25] = [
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
    "fly",
    "railway",
    "supabase",
    "helm",
    "pulumi",
    "cdk",
    "eas",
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
            let here = folder.to_string_lossy();
            let line = a.subject.replace("${PWD}", &here).replace("$PWD", &here);
            let Script { text, runs, .. } = script(&line);
            let acts = Acts {
                reaches: &REACHES_OUT,
                verbs: &VERBS,
            };
            folder.as_os_str().is_empty()
                || away
                || hides(&text)
                || tilde(&text)
                || fills_in(&text, runs)
                || strays(&line, folder)
                || parts(&text).iter().any(|c| goes_home(c))
                || acts.in_line(&text, runs)
                || reached_in(&text)
                    .iter()
                    .any(|c| c.contains("://") || command(c, folder))
        }
        Kind::Tool | Kind::Other => false,
    }
}

fn command(line: &str, folder: &Path) -> bool {
    let edge = |c: char| " ><&;|(){}=".contains(c);
    let named = |w: &str| {
        let program = base(w);
        program == ROOT || NETWORK.contains(&program) || DELETE.contains(&program)
    };
    let away = |w: &str| {
        let away = (w.starts_with('/') && w != "/dev/null") || w.contains("..");
        let unseen = w.contains('$') && w.contains("/..");
        unseen || (away && outside(w, folder))
    };
    let mut words = line.split(edge);
    words.any(|w| named(w) || w.split(':').any(away))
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
