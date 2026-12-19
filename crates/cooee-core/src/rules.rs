//! A persona's access rules' types (#3 ports the rule book, its matching and its asks): what a rule answers and the
//! harness request a persona's three-button card keeps.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::action::Kind;

/// What a rule answers; the strictest matching one wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[expect(missing_docs, reason = "each names its answer")]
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

/// A harness's permission request: shed's id, the harness's one-time options and the rule Always allow saves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    /// Shed's request id.
    pub id: String,
    /// The harness's allow-once option id.
    pub allow: String,
    /// The harness's reject-once option id.
    pub deny: String,
    /// What Always allow saves.
    pub rule: Rule,
}

/// The host of `url`, as a rule matches it: no scheme, user, port or path (`\\` ends it, as in a browser), lowercase, no trailing dot.
pub(crate) fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let at = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
    let at = at.rsplit_once('@').map_or(at, |(_, h)| h);
    let at = match at.find(']') {
        Some(end) if at.starts_with('[') => &at[..=end],
        _ => at.split(':').next().unwrap_or_default(),
    };
    at.trim_end_matches('.').to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_drops_scheme_user_port_and_path() {
        assert_eq!(host("https://u:p@sec.gov:443/a?b#c"), "sec.gov");
        assert_eq!(host("example.com/x"), "example.com");
        assert_eq!(host("http://u@[::1]:8080/x"), "[::1]");
        assert_eq!(host("[fe80::1]"), "[fe80::1]");
    }

    #[test]
    fn a_host_is_compared_lowercase_without_its_trailing_dot_or_backslash_path() {
        assert_eq!(host("https://EVIL.com./x"), "evil.com");
        assert_eq!(host("https://evil.com\\@good.com/"), "evil.com");
        assert_eq!(host("http://[FE80::1]:80/"), "[fe80::1]");
    }
}
