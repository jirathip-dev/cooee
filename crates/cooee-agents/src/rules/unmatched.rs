use std::path::Path;

use super::{Asks, Effect, Rules};
use crate::action::Action;

impl Rules {
    /// What an action no rule matches gets: denied under the old `deny` policy, else the mode's answer.
    #[must_use]
    pub fn unmatched(
        asks: Asks,
        policy: Option<&str>,
        (a, folder): (&Action, &Path),
        deletes: bool,
    ) -> Effect {
        match policy {
            Some("deny") => Effect::Deny,
            _ => asks.unmatched(a, folder, deletes),
        }
    }

    /// Refuses MCP tool `server/tool` in `folder` when a deny rule matches it: the rule's words.
    pub fn denied_tool(&self, folder: &Path, (server, tool): (&str, &str)) -> Result<(), String> {
        let verdict = self.decide(&Action::tool(server, tool), folder, Effect::Ask);
        match verdict.rule.filter(|_| verdict.effect == Effect::Deny) {
            Some(r) => Err(format!("{server}/{tool}: {}", r.words())),
            None => Ok(()),
        }
    }
}
