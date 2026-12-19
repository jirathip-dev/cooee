//! The personas' wire types: the agents a persona can run on, the models each offered, a memory note's text, and
//! the persona panel (its routines, memory, skills and the "teach" actions), all typed, never a screen.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    action::Kind,
    agents::Agent,
    memory::Note,
    provider::{AccountSignIn, Gap},
};

/// One ACP agent as the agent picker lists it (`GET /agents`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRow {
    /// Its id.
    pub id: String,
    /// Its name, if shed has one.
    pub name: Option<String>,
    /// Its icon, if any.
    pub icon: Option<String>,
    /// The provider that reads its tool calls.
    pub provider: Option<String>,
    /// The efforts it takes.
    pub efforts: Vec<String>,
    /// What this harness can't be told.
    pub gaps: Vec<GapRow>,
    /// Its default account's sign-in state.
    pub sign_in: Option<AccountSignIn>,
}

/// A harness gap: the kind of tool it can't ask about (none: a general gap) and its line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GapRow {
    /// The kind it doesn't ask about.
    pub kind: Option<Kind>,
    /// The line shown for it.
    pub words: String,
}

impl From<Gap> for GapRow {
    fn from(g: Gap) -> Self {
        let kind = match g {
            Gap::AsksNot(k) => Some(k),
            Gap::PersonalFiles | Gap::StillOn(_) | Gap::AsksAll => None,
        };
        Self {
            kind,
            words: g.words(),
        }
    }
}

/// The models an agent offered on an account (`GET /models`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelList {
    /// The ACP agent.
    pub agent: String,
    /// The account (empty: the system default).
    pub account: String,
    /// When a session last reported them (Unix ms).
    pub seen: u64,
    /// Each model's id and name.
    pub models: Vec<[String; 2]>,
    /// Each model family's short name and its newest model.
    pub short: BTreeMap<String, String>,
}

/// A memory note's text (`POST`/`PUT` on a memory).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteText {
    /// The note.
    pub text: String,
}

/// A routine (or the heartbeat) as the persona panel lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineRow {
    /// Its id (`heartbeat` for the heartbeat).
    pub id: String,
    /// Its name.
    pub name: String,
    /// When it runs.
    pub when: String,
    /// Whether it runs.
    pub on: bool,
    /// Its inbound webhook URL, for a webhook routine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Its last run or POST, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A skill: its name and one line on when to use it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillRow {
    /// Its name.
    pub name: String,
    /// When to use it.
    pub description: String,
}

/// A "teach" action a chat offers its persona (`skill`: save as a skill, `routine`: make it a routine).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Teach {
    /// Its label.
    pub label: String,
    /// Its action, as `POST /personas/{id}/teach` takes it.
    pub action: String,
}

/// `POST /personas/{id}/teach`: thread `thread` is asked to do `action`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeachAsk {
    /// The teach action (`skill` or `routine`).
    pub action: String,
    /// The persona's chat it is asked in.
    pub thread: String,
}

/// A skill by name: `POST /personas/{id}/library` adds it from the library.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillName {
    /// Its name.
    pub name: String,
}

/// `GET /personas/{id}/panel`: the persona and what its panel shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonaPanel {
    /// The persona.
    pub persona: Agent,
    /// Its routines and heartbeat.
    pub routines: Vec<RoutineRow>,
    /// Its memory.
    pub notes: Vec<Note>,
    /// Its skills.
    pub skills: Vec<SkillRow>,
    /// The library's skills it hasn't got.
    pub library: Vec<SkillRow>,
    /// What a chat can teach it.
    pub teach: Vec<Teach>,
}
