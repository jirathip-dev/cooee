use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};

use super::{
    Consolidate, Heartbeat, Seat,
    route::{self, WhoCanMessage},
};
use crate::mcp;

/// What an agent is (#159), apart from its name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    #[default]
    #[serde(rename = "", alias = "orchestrator")]
    Plain,
    Chief,
}

/// How an agent's native chat reads (#242).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    #[default]
    Chat,
    Detailed,
}

/// How loud an agent's pushes are (#895): every push, only cards waiting on the owner, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Notify {
    All,
    Needs,
    None,
}

impl Notify {
    /// Whether a push goes out at this level; `owner`: it is about a card waiting on the owner.
    #[must_use]
    pub const fn lets(self, owner: bool) -> bool {
        match self {
            Self::All => true,
            Self::Needs => owner,
            Self::None => false,
        }
    }
}

/// One agent: JSON on `/personas`; `agent.toml` is this without `id`, `character`, `instructions`, `version` and `unknown`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Agent {
    /// A lent persona receives no private memory.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub lent: bool,
    /// Its folder's name: lowercase letters, digits and `-`.
    pub id: String,
    /// Its name, for display only.
    pub name: String,
    /// Its role (#159).
    pub role: Role,
    /// How its chat reads (#242): `chat` unless set.
    pub style: Style,
    /// Retired (#1080): the repos or fleets it covered; read, logged and ignored.
    #[serde(skip_serializing)]
    pub fleets: crate::Retired,
    /// An image (`https://…` or `data:image/…`) or a theme's sprite id; none: its initials.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    /// `CHARACTER.md`: who it is, its tone.
    pub character: String,
    /// `INSTRUCTIONS.md`: its standing rules.
    pub instructions: String,
    /// An owned folder, or `scratch` (or empty): each chat's own.
    pub folder: String,
    /// The ACP agent (`shed agents`).
    pub agent: String,
    /// The default model (empty: the agent's).
    pub model: String,
    /// The default effort (empty: the agent's).
    pub effort: String,
    /// Retired (#1291): the machine it ran on; read and ignored, dropped on save.
    #[serde(skip_serializing)]
    pub machine: crate::Retired,
    /// Retired (#1080): the plugins attached to it; read, logged and ignored.
    #[serde(skip_serializing)]
    pub plugins: crate::Retired,
    /// Retired (#1000): the agents it could ask; read and ignored.
    #[serde(skip_serializing)]
    pub can_message: Vec<String>,
    /// Who may ask it with `ask_persona` (#1000).
    #[serde(skip_serializing_if = "WhoCanMessage::is_anyone")]
    pub who_can_message: WhoCanMessage,
    /// Pinned to the native app's Home row (#139); unpinned is left out of `agent.toml`, as legacy wrote it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// Retired (#1269): its chat was a list of topics; read and ignored, it has one chat.
    #[serde(skip_serializing)]
    pub topics_on: crate::Retired,
    /// Its one chat's thread (#996, #1269), made on its first message; a save never changes it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub main: String,
    /// Its provider's account (none: the one the chat names); a save that leaves it out keeps it, an empty one clears it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The ACP agent's settings file (its hooks are the agent's guard).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<PathBuf>,
    /// Variables for the agent: plain text (a `{thread}` in it is the thread's id), or `secret:<NAME>`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// The MCP servers it picks from the registry (#56).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<mcp::Pick>,
    /// Retired (#1037): the sites its browser could open; read, logged and ignored.
    #[serde(skip_serializing)]
    pub sites: crate::Retired,
    /// shed's approval policy: `ask`, `allow` or `deny`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy: Option<String>,
    /// The agents its chats may continue on when this one hits a usage limit (#76), in the order offered.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fallback: Vec<Seat>,
    /// Its consolidation routine (#219); a save that leaves it out keeps it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consolidate: Option<Consolidate>,
    /// Its heartbeat (#498); a save that leaves it out keeps it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heartbeat: Option<Heartbeat>,
    /// Its inbox (#220); set on the Mac, a save keeps it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mail: Option<crate::mail::Inbox>,
    /// Retired (#1037): the desk its `desk` tool drove; read, logged and ignored.
    #[serde(skip_serializing)]
    pub desk: crate::Retired,
    /// What a call's utterance is told before it (#663), in place of [`super::SPOKEN`]; empty: nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spoken: Option<String>,
    /// The kit of cards its replies may use (#776), one of [`super::show::NAMES`] or `none` (text only); unset: `show` (#854).
    #[serde(skip_serializing_if = "Option::is_none", alias = "blocks")]
    pub cards: Option<String>,
    /// What it is for (#802); none: Chief's routing tool doesn't list it. A save that leaves it out keeps it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<route::Purpose>,
    /// How Chief reaches it (#802); none: delegate. A save that leaves it out keeps it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<route::Mode>,
    /// Retired (#1080): the plugin profile it stood on; read, logged and ignored.
    #[serde(skip_serializing)]
    pub profile: crate::Retired,
    /// How loud its pushes are (#895); none: [`Agent::notify_level`]'s default. A save that leaves it out keeps it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify: Option<Notify>,
    /// Its files' `disk::version` when read; a save naming an older one is refused (#360), one naming none isn't.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// The keys of its `agent.toml` this version doesn't know, which it ignores (#145); never saved.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unknown: Vec<String>,
}

impl Agent {
    /// What its panel warns of: the keys of its `agent.toml` this version ignores.
    #[must_use]
    pub fn warning(&self) -> Option<String> {
        let keys: Vec<String> = self.unknown.iter().map(|k| format!("“{k}”")).collect();
        let settings = match keys.len() {
            0 => return None,
            1 => "a setting",
            _ => "settings",
        };
        let off = if self.unknown.iter().any(|k| k.starts_with("mcp[")) {
            " Until then, that connector is off."
        } else {
            ""
        };
        let keys = keys.join(", ");
        Some(format!(
            "agent.toml has {settings} this Cooee doesn’t know: {keys}. Fix the spelling or update Cooee.{off}"
        ))
    }

    /// The picks its chats start with and may call: `mcp` without those that have a key this version doesn't know.
    pub fn connectors(&self) -> impl Iterator<Item = &mcp::Pick> {
        let picks = self.mcp.iter().enumerate();
        picks.filter_map(|(i, p)| (!mcp::unread(&self.unknown, i)).then_some(p))
    }

    /// The kit of cards its replies may use: as set, `show` when unset, none for `none`.
    #[must_use]
    pub fn kit(&self) -> Option<super::show::Kit> {
        match self.cards.as_deref() {
            Some(super::show::NONE) => None,
            set => super::show::kit(set.unwrap_or(super::show::DEFAULT)),
        }
    }

    /// How loud its pushes are: as set, else all for Chief and needs-you for any other.
    #[must_use]
    pub fn notify_level(&self) -> Notify {
        self.notify.unwrap_or(if self.role == Role::Chief {
            Notify::All
        } else {
            Notify::Needs
        })
    }

    /// The folder its chats work in; none: each chat's own.
    #[must_use]
    pub fn work_folder(&self) -> Option<PathBuf> {
        (!matches!(self.folder.as_str(), "" | "scratch")).then(|| PathBuf::from(&self.folder))
    }

    /// Where its one chat works (#996): its folder, else the home folder.
    #[must_use]
    pub fn main_folder(&self) -> PathBuf {
        self.work_folder()
            .or_else(|| crate::env_var("HOME").map(PathBuf::from))
            .unwrap_or_default()
    }

    /// How Chief reaches it: its own mode, else delegate.
    #[must_use]
    pub fn mode(&self) -> route::Mode {
        self.mode.unwrap_or(route::Mode::Delegate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_app_reads_a_bot_with_newer_settings() {
        let newer = r#"{ "id": "kai", "name": "Kai", "agent": "a", "fuse": { "x": 1 },
            "purpose": { "role": "r", "use": "u", "fuse": 1 }, "mail": { "on": true, "fuse": 1 },
            "consolidate": { "on": false, "fuse": 1 }, "heartbeat": { "on": true, "fuse": 1 },
            "fallback": [{ "agent": "b", "fuse": 1 }], "mcp": [{ "server": "gh", "fuse": 1 }] }"#;
        let kai: Agent = serde_json::from_str(newer).unwrap();
        assert_eq!((kai.name.as_str(), kai.mcp.len()), ("Kai", 1));
        assert!(kai.heartbeat.unwrap().on && !kai.consolidate.unwrap().on);
    }

    #[test]
    fn a_warning_names_the_keys_and_the_connector_that_is_off() {
        let warned = |keys: &[&str]| {
            let unknown = keys.iter().map(|k| (*k).to_owned()).collect();
            let agent = Agent {
                unknown,
                ..Agent::default()
            };
            agent.warning()
        };
        assert_eq!(warned(&[]), None);
        let one = warned(&["fuse"]).unwrap();
        assert!(one.contains("a setting") && one.contains("“fuse”") && !one.contains("off"));
        let two = warned(&["fuse", "mcp[0].tool"]).unwrap();
        assert!(two.contains("settings") && two.contains("connector is off"));
    }
}
