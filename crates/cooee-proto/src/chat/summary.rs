use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The turn in progress: what the page shows beyond the committed items.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    /// The reply so far.
    pub text: String,
    /// shed's reported state (`working`, `blocked`, `done`, `error`), `limited` (shed's `rate-limited`), or `ended`.
    pub state: String,
    /// The state's note: `limited`'s is the reset time, when the harness says one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The session's context use, as the agent last reported it (ACP's `usage_update`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<crate::shed_proto::AcpUsage>,
    /// What the session's agent supports, as shed reported it; absent from an older shed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<crate::shed_proto::Capabilities>,
    /// The session's current effort, as shed last reported or set it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The session's current permission policy, as shed last reported or set it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<crate::shed_proto::Policy>,
    /// Its screen on the bots' computer; none: it isn't using one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<super::Screen>,
    /// What the agent is doing now, as a short phrase from its newest live event (#1272).
    #[serde(skip)]
    pub doing: Option<String>,
}

impl Turn {
    /// Takes shed's reported `state` and its `note`, with a session's own states as the neutral ones.
    pub fn report(&mut self, state: &str, note: Option<String>) {
        let (state, note) = match state {
            "rate-limited" => ("limited", note),
            "waiting-approval" => ("blocked", note),
            "running" => ("working", None),
            "hibernated" => ("done", None),
            state => (state, note),
        };
        state.clone_into(&mut self.state);
        self.note = note;
    }

    /// Takes `s`'s capabilities, effort, policy and usage, returning whether any changed.
    pub fn apply_session(&mut self, s: &crate::shed_proto::AcpSession) -> bool {
        let mut changed = s.usage.as_ref().is_some_and(|u| self.measure(u));
        let caps = (s.capabilities != crate::shed_proto::Capabilities::default())
            .then_some(s.capabilities);
        if caps.is_some() && caps != self.capabilities {
            self.capabilities = caps;
            changed = true;
        }
        if s.effort.is_some() && s.effort != self.effort {
            self.effort.clone_from(&s.effort);
            changed = true;
        }
        if s.policy.is_some() && s.policy != self.policy {
            self.policy = s.policy;
            changed = true;
        }
        changed
    }

    /// Keeps how full the agent's context is; a reading with a part missing changes nothing, as older apps can't read one.
    pub fn measure(&mut self, usage: &crate::shed_proto::AcpUsage) -> bool {
        let whole = usage.used.is_some() && usage.size.is_some();
        let changed = whole && self.context.as_ref() != Some(usage);
        if changed {
            self.context = Some(usage.clone());
        }
        changed
    }

    /// Plain-word display label for a wire effort string.
    #[must_use]
    pub fn effort_word(raw: &str) -> &'static str {
        match raw {
            "minimal" | "low" => "Quick",
            "high" | "xhigh" | "max" => "Think harder",
            _ => "Normal",
        }
    }

    /// Wire effort value for a plain-word choice (or accepted wire effort).
    #[must_use]
    pub fn parse_effort(word: &str) -> Option<&'static str> {
        match word {
            "Quick" | "low" => Some("low"),
            "Normal" | "medium" => Some("medium"),
            "Think harder" | "high" => Some("high"),
            "minimal" => Some("minimal"),
            "xhigh" => Some("xhigh"),
            "max" => Some("max"),
            _ => None,
        }
    }

    /// Plain-word display label for a session permission policy.
    #[must_use]
    pub fn mode_word(policy: Option<crate::shed_proto::Policy>) -> &'static str {
        match policy {
            Some(crate::shed_proto::Policy::Allow) => "Go ahead",
            _ => "Ask me first",
        }
    }

    /// Session permission policy for a plain-word choice (or accepted wire policy).
    #[must_use]
    pub fn parse_mode(word: &str) -> Option<crate::shed_proto::Policy> {
        match word {
            "Ask me first" | "ask" => Some(crate::shed_proto::Policy::Ask),
            "Go ahead" | "allow" => Some(crate::shed_proto::Policy::Allow),
            "deny" => Some(crate::shed_proto::Policy::Deny),
            "judge" => Some(crate::shed_proto::Policy::Judge),
            _ => None,
        }
    }
}

/// One row of the thread list.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Summary {
    /// The thread's id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// The agent.
    pub agent: String,
    /// The provider account it runs with (empty: the system default).
    pub account: String,
    /// Its agent profile's id (empty: Plain), or its persona's.
    pub profile: String,
    /// Its persona's id (#126; empty: none, or one deleted).
    pub persona: String,
    /// Its persona's name (#159; empty: none).
    pub persona_name: String,
    /// Its persona's role (#159).
    pub persona_role: crate::agents::Role,
    /// The working folder.
    pub folder: PathBuf,
    /// The state: `connecting`, `unconnected` (its start failed), `working`, `blocked`, `done`, `error`, `limited`, `ended` or empty.
    pub state: String,
    /// The state's reason: shed's note, or what ended it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The last item's text, short.
    pub last: String,
    /// When the last item was made, in Unix milliseconds (none: no items).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    /// Whether it has items the owner hasn't seen.
    pub unread: bool,
    /// How many: the agent's items past the owner's read mark (the row's badge).
    pub unseen: usize,
    /// Archived: listed apart until restored.
    pub archived: bool,
    /// A setup chat (#270).
    pub setup: bool,
    /// A room's member personas, in room order (#154).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// A linked exchange's asker (#177): the thread whose persona asked this one's.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub asked_by: String,
    /// A past session (#1269): the persona's one chat it was a topic of before.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub past: String,
    /// The routine that started it or sent its last message (#75; empty: none).
    pub routine: String,
    /// Its pushes stay off until this time, in Unix milliseconds (#878; 0: not muted).
    #[serde(skip_serializing_if = "crate::is_zero")]
    pub muted: u64,
}
