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
    pub(crate) fn of_policy(policy: Option<&str>) -> Self {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{Rule, Rules};

    fn act(kind: Kind, subject: &str) -> Action {
        Action {
            kind,
            subject: subject.to_owned(),
            folder: None,
            why: None,
        }
    }

    #[test]
    fn each_mode_asks_or_runs_a_plain_command_an_outside_write_a_network_call_an_rm_and_a_push() {
        let folder = Path::new("/w");
        let cases = [
            (act(Kind::Run, "cargo test -p export"), false),
            (act(Kind::Read, "src/a.rs"), false),
            (act(Kind::Edit, "/w/src/a.rs"), false),
            (act(Kind::Edit, "/etc/hosts"), true),
            (act(Kind::Edit, "src/../../etc/hosts"), true),
            (act(Kind::Run, "echo hi > /tmp/x"), true),
            (act(Kind::Run, "cat ../secret"), true),
            (act(Kind::Fetch, "https://docs.rs/csv"), true),
            (act(Kind::Run, "curl -s example.com"), true),
            (act(Kind::Run, "cargo build && wget x.io/a"), true),
            (act(Kind::Run, "rm -rf target"), true),
            (act(Kind::Run, "/bin/rm a.txt"), true),
            (act(Kind::Run, "git push origin main"), true),
            (act(Kind::Run, "git -C . push"), true),
            (act(Kind::Run, "git status"), false),
            (act(Kind::Run, "ls $(cat x)"), true),
        ];
        let rules = Rules::default();
        for (a, risky) in cases {
            for (mode, effect) in [
                (Asks::All, Effect::Ask),
                (Asks::Skip, Effect::Allow),
                (Asks::Risky, if risky { Effect::Ask } else { Effect::Allow }),
            ] {
                let got = rules.decide(&a, folder, mode.unmatched(&a, folder, false));
                assert_eq!(got.effect, effect, "{mode:?} {a:?}");
            }
        }
        let away = Action {
            folder: Some("/elsewhere".to_owned()),
            ..act(Kind::Run, "make")
        };
        assert_eq!(Asks::Risky.unmatched(&away, folder, false), Effect::Ask);
        let gone = act(Kind::Edit, "/w/a.rs");
        assert_eq!(Asks::Risky.unmatched(&gone, folder, true), Effect::Ask);
        assert_eq!(
            Asks::Risky.unmatched(&gone, Path::new(""), false),
            Effect::Ask
        );
    }

    #[test]
    fn always_allow_and_deny_rules_answer_before_every_mode() {
        let folder = Path::new("/w");
        let rule = |effect: &str, pattern: &str| {
            let mut r = Rule::parse(effect, "run", pattern, None).unwrap();
            r.folder = Some(folder.to_path_buf());
            r
        };
        let rules = Rules {
            asks: None,
            rule: vec![rule("allow", "git push *"), rule("deny", "cargo publish *")],
        };
        for mode in [Asks::All, Asks::Risky, Asks::Skip] {
            let decide = |line: &str| {
                let a = act(Kind::Run, line);
                rules
                    .decide(&a, folder, mode.unmatched(&a, folder, false))
                    .effect
            };
            assert_eq!(decide("git push origin x"), Effect::Allow, "{mode:?}");
            assert_eq!(decide("cargo publish --dry-run"), Effect::Deny, "{mode:?}");
        }
    }
}
