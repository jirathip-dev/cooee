//! A persona's MCP picks (#56); #3 ports the registry, its servers and the proxy.

use serde::{Deserialize, Serialize};

/// A profile's pick (`[[mcp]]` in its file): a server, and the tools it may use (none: all).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    /// The server's name.
    pub server: String,
    /// The allowed tools; none: every tool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    /// The account it calls as; none: a server with no sign-in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl Pick {
    /// Whether it lets `tool` run.
    #[must_use]
    pub fn allows(&self, tool: &str) -> bool {
        self.tools
            .as_ref()
            .is_none_or(|t| t.iter().any(|t| t == tool))
    }
}

/// Whether `name` is a variable's name: letters, digits and `_`, not starting with a digit.
#[must_use]
pub fn var(name: &str) -> bool {
    name.bytes().next().is_some_and(|b| !b.is_ascii_digit())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_with_no_tools_allows_every_tool_and_names_are_variables() {
        let all = Pick {
            server: "gh".to_owned(),
            tools: None,
            account: None,
        };
        let some = Pick {
            tools: Some(vec!["read".to_owned()]),
            ..all.clone()
        };
        assert!(all.allows("write") && some.allows("read") && !some.allows("write"));
        assert!(var("FLIGHTS_KEY") && var("_x1"));
        assert!(!var("") && !var("1X") && !var("A-B"));
    }
}
