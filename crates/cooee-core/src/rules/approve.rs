//! A harness's permission request, decided without the hub: read the ACP call, answer it by rule or mode, keep the
//! harness's one-time options, draw the three-button card, and map a tap (Allow, Always allow, Deny) to the harness.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{Asked, Asks, Effect, Rule, Rules, Verdict, hidden};
use crate::{
    Body, Card,
    action::{Action, Call, Kind},
    shed_proto::ApprovalOption,
};

/// The ACP tool call a permission request names: its title, kind, paths, raw input and tool call id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Request {
    /// The agent's title (the request's tool when it has none).
    pub title: String,
    /// ACP's kind.
    pub kind: Option<String>,
    /// ACP's `locations` paths.
    pub locations: Vec<PathBuf>,
    /// ACP's `rawInput`.
    pub raw_input: Option<Value>,
    /// The tool call's id, whose row a rule's answer marks.
    pub tool_call: Option<String>,
}

impl Request {
    /// Reads `call` (ACP's tool call, as shed passes it on) of a request for `tool`.
    #[must_use]
    pub fn of(tool: &str, call: Option<&Value>) -> Self {
        let field = |k: &str| call.and_then(|c| c.get(k)).and_then(Value::as_str);
        let locations = (call
            .and_then(|c| c.get("locations"))
            .and_then(Value::as_array))
        .into_iter()
        .flatten()
        .filter_map(|l| l.get("path").and_then(Value::as_str).map(PathBuf::from))
        .collect();
        Self {
            title: field("title").unwrap_or(tool).to_owned(),
            kind: field("kind").map(str::to_owned),
            locations,
            raw_input: call.and_then(|c| c.get("rawInput")).cloned(),
            tool_call: field("toolCallId").map(str::to_owned),
        }
    }

    /// The call as an [`Action`] reads it.
    #[must_use]
    pub fn call(&self) -> Call<'_> {
        Call {
            title: &self.title,
            kind: self.kind.as_deref(),
            locations: &self.locations,
            raw_input: self.raw_input.as_ref(),
            execute: None,
        }
    }

    /// Whether ACP calls it a delete, which the risky mode always asks about.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn deletes(&self) -> bool {
        self.kind.as_deref() == Some("delete")
    }
}

/// The harness's one-time option of `kind`, else the first whose kind or id starts with `prefix`; empty: none.
#[must_use]
pub(crate) fn harness_option(options: &[ApprovalOption], kind: &str, prefix: &str) -> String {
    let o = options.iter().find(|o| o.kind == kind);
    let o = o.or_else(|| options.iter().find(|o| o.kind.starts_with(prefix)));
    let o = o.or_else(|| options.iter().find(|o| o.id.starts_with(prefix)));
    o.map_or_else(String::new, |o| o.id.clone())
}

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

impl Asked {
    /// Shed's request `id` with the harness's `options`, and the rule Always allow would save for `a` in `folder`.
    #[must_use]
    pub fn of(id: String, options: &[ApprovalOption], a: &Action, folder: &Path) -> Self {
        Self {
            id,
            allow: harness_option(options, "allow_once", "allow"),
            deny: harness_option(options, "reject_once", "reject"),
            rule: Rule::proposed(a, folder),
        }
    }

    /// The harness option a rule's verdict answers with (`None`: it asks the owner).
    #[must_use]
    pub fn ruled(&self, verdict: &Verdict) -> Option<&str> {
        match verdict.effect {
            Effect::Ask => None,
            Effect::Allow => Some(&self.allow),
            Effect::Deny => Some(&self.deny),
        }
    }

    /// The harness option the owner's tap (`allow`, `always` or `deny`) sends.
    pub fn harness(&self, option: &str) -> Result<&str, String> {
        match option {
            "allow" | "always" => Ok(&self.allow),
            "deny" => Ok(&self.deny),
            o => Err(format!("no option {o}: allow, always or deny")),
        }
    }

    /// The rule Always allow saves at `now`, made by the card.
    #[must_use]
    pub fn always(&self, now: u64) -> Rule {
        Rule {
            by: "card".to_owned(),
            at: now,
            ..self.rule.clone()
        }
    }
}

/// The persona's three-button card for `a` (Allow, Always allow <what>, Deny), keeping `asked` so a restart can answer;
/// a command hiding another (`$(..)`, backticks) gets no Always allow, as no saved rule would ever answer it.
#[must_use]
pub fn approval(a: Action, asked: Asked, folder: Option<&Path>, request: &Request) -> Body {
    let option = |id: &str, name: String, kind: &str| ApprovalOption {
        id: id.to_owned(),
        name,
        kind: kind.to_owned(),
    };
    let sticks = !(a.kind == Kind::Run && hidden(&a.subject));
    let always = sticks.then(|| {
        let what = format!("Always allow {}", asked.rule.what());
        option("always", what, "allow_always")
    });
    let options = [Some(option("allow", "Allow".to_owned(), "allow_once"))]
        .into_iter()
        .chain([
            always,
            Some(option("deny", "Deny".to_owned(), "reject_once")),
        ])
        .flatten()
        .collect();
    let mut card = Card {
        action: Some(a.kind),
        folder: folder.map(|f| f.display().to_string()),
        why: a.why,
        request: Some(Box::new(asked)),
        ..Card::default()
    };
    card.reach.paths = request
        .locations
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    card.reach.call.clone_from(&request.tool_call);
    Body::Approval {
        tool: a.subject,
        options,
        tapped: None,
        chosen: None,
        card,
    }
}
