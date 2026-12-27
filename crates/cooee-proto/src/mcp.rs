use serde::{Deserialize, Serialize};

/// A profile's pick (`[[mcp]]` in its file): a server, and the tools it may use (none: all).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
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

/// Whether pick `i` of an agent has a key among its `unknown` ones, so what it allows can't be told.
#[must_use]
pub fn unread(unknown: &[String], i: usize) -> bool {
    let row = format!("mcp[{i}]");
    let mut keys = unknown.iter().filter_map(|k| k.strip_prefix(&row));
    keys.any(|k| k.starts_with(['.', '[']))
}

impl Pick {
    /// Whether it lets `tool` run.
    #[must_use]
    pub fn allows(&self, tool: &str) -> bool {
        self.tools
            .as_ref()
            .is_none_or(|t| t.iter().any(|t| t == tool))
    }

    /// Itself, or when it names no tools, limited to those the same server's pick in `had` allowed.
    #[must_use]
    pub fn within(mut self, had: &[Self]) -> Self {
        if self.tools.is_none() {
            let same = || had.iter().filter(|h| h.server == self.server);
            let old = same()
                .find(|h| h.account == self.account)
                .or_else(|| same().find(|h| h.tools.is_some()));
            self.tools = old.and_then(|h| h.tools.clone());
        }
        self
    }
}
