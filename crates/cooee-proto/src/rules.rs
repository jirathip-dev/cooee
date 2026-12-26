use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{action::Kind, shed_proto::ApprovalOption};

mod ansi;
mod approve;
mod asks;
mod brief;
mod glob;
mod known;
mod offer;
mod place;
mod programs;
mod reach;
mod rule;
mod script;

pub use approve::Request;
pub use asks::Asks;
pub use brief::Brief;
pub use known::runs_alone;
pub use offer::{approval, harness_option};
pub use place::Place;
pub use reach::{commands, hidden, reached, spaced};
pub use rule::{exactly, strays};

/// What a rule answers; the strictest matching one wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    Allow,
    Ask,
    Deny,
}

/// One rule: an effect on the actions of a kind whose subject matches a pattern, in a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// Its id, as a note's.
    #[serde(default)]
    pub id: String,
    /// What it answers.
    pub effect: Effect,
    /// The kind of action it is about.
    pub kind: Kind,
    /// A path glob, command words with a last `*`, a host glob, a `server/tool` glob or a title glob, by kind.
    pub pattern: String,
    /// It applies in this folder and inside it; none: in any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// `card`, `settings` or `starter`.
    #[serde(default)]
    pub by: String,
    /// When it was made, in Unix milliseconds.
    #[serde(default)]
    pub at: u64,
}

/// The answer to one action, and the rule that gave it (none: the persona's policy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// The answer.
    pub effect: Effect,
    /// The rule that decided it.
    pub rule: Option<Rule>,
}

/// A harness's permission request: shed's id, the harness's options, one-time where it has them, and the rule Always allow saves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    /// Shed's request id.
    pub id: String,
    /// The harness's allow-once option id, else its lasting one.
    pub allow: String,
    /// The harness's reject-once option id, else its lasting one.
    pub deny: String,
    /// What Always allow saves.
    pub rule: Rule,
    /// The harness's own `allow` and `deny` options, whose kinds say whether they last.
    #[serde(default)]
    pub offered: Vec<ApprovalOption>,
    /// What it asks for, in one line.
    #[serde(default)]
    pub brief: Brief,
}

/// The host of `url`, as a rule matches it: no scheme, user, port or path (`\\` ends it, as in a browser), lowercase, no trailing dot.
#[must_use]
pub fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let at = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
    let at = at.rsplit_once('@').map_or(at, |(_, h)| h);
    let at = match at.find(']') {
        Some(end) if at.starts_with('[') => &at[..=end],
        _ => at.split(':').next().unwrap_or_default(),
    };
    at.trim_end_matches('.').to_ascii_lowercase()
}
