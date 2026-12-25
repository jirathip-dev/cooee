use cooee_proto::PersonaBird;
use cooee_proto::action::Kind;
use cooee_proto::agents::route::WhoCanMessage;
use cooee_proto::agents::{Agent, Role, Style};
use cooee_proto::api::{AgentRow, GapRow, ModelList, PersonaPanel};

use super::connectors::ConnectorPick;
use super::memory::MemoryNote;
use super::routines::RoutineItem;
use super::signins::AccountState;
use super::skills::{SkillItem, TeachAction};

/// Full persona configuration for the panel and edit sheet.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PersonaDetail {
    pub id: String,
    pub name: String,
    pub chief: bool,
    pub bird: PersonaBird,
    pub avatar: Option<String>,
    pub character: String,
    pub instructions: String,
    pub style: Style,
    pub who_can_message: WhoCanMessage,
    pub folder: String,
    pub agent: String,
    pub model: String,
    pub effort: String,
    pub pinned: bool,
    pub account: Option<String>,
    pub mcp: Vec<ConnectorPick>,
    pub version: String,
}

impl From<Agent> for PersonaDetail {
    fn from(a: Agent) -> Self {
        let bird = PersonaBird::of(a.avatar.as_deref(), &a.id);
        Self {
            chief: a.role == Role::Chief,
            id: a.id,
            name: a.name,
            bird,
            avatar: a.avatar,
            character: a.character,
            instructions: a.instructions,
            style: a.style,
            who_can_message: a.who_can_message,
            folder: a.folder,
            agent: a.agent,
            model: a.model,
            effort: a.effort,
            pinned: a.pinned,
            account: a.account,
            mcp: a.mcp.into_iter().map(Into::into).collect(),
            version: a.version,
        }
    }
}

impl PersonaDetail {
    #[must_use]
    pub(crate) fn into_agent(self) -> Agent {
        Agent {
            id: self.id,
            name: self.name,
            role: if self.chief {
                Role::Chief
            } else {
                Role::default()
            },
            avatar: self.avatar,
            character: self.character,
            instructions: self.instructions,
            style: self.style,
            who_can_message: self.who_can_message,
            folder: self.folder,
            agent: self.agent,
            model: self.model,
            effort: self.effort,
            pinned: self.pinned,
            account: Some(self.account.unwrap_or_default()),
            mcp: self.mcp.into_iter().map(Into::into).collect(),
            version: self.version,
            ..Agent::default()
        }
    }
}

/// `GET /personas/{id}/panel`: everything the persona panel shows.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PersonaPanelData {
    pub persona: PersonaDetail,
    pub routines: Vec<RoutineItem>,
    /// What it remembers, newest first.
    pub notes: Vec<MemoryNote>,
    pub skills: Vec<SkillItem>,
    pub library: Vec<SkillItem>,
    pub teach: Vec<TeachAction>,
}

impl From<PersonaPanel> for PersonaPanelData {
    fn from(p: PersonaPanel) -> Self {
        Self {
            persona: p.persona.into(),
            routines: p.routines.into_iter().map(Into::into).collect(),
            notes: p.notes.into_iter().rev().map(Into::into).collect(),
            skills: p.skills.into_iter().map(Into::into).collect(),
            library: p.library.into_iter().map(Into::into).collect(),
            teach: p.teach.into_iter().map(Into::into).collect(),
        }
    }
}

/// One harness gap reported by the server (`GapRow`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AgentGap {
    pub kind: Option<Kind>,
    pub words: String,
}

impl From<GapRow> for AgentGap {
    fn from(g: GapRow) -> Self {
        Self {
            kind: g.kind,
            words: g.words,
        }
    }
}

/// One installed ACP agent as the agent picker lists it (`GET /agents`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AgentOption {
    pub id: String,
    pub name: Option<String>,
    pub icon: Option<String>,
    pub provider: Option<String>,
    pub efforts: Vec<String>,
    pub gaps: Vec<AgentGap>,
    pub sign_in: Option<AccountState>,
}

impl From<AgentRow> for AgentOption {
    fn from(a: AgentRow) -> Self {
        Self {
            id: a.id,
            name: a.name,
            icon: a.icon,
            provider: a.provider,
            efforts: a.efforts,
            gaps: a.gaps.into_iter().map(Into::into).collect(),
            sign_in: a.sign_in.map(Into::into),
        }
    }
}

/// One model id + display name.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ModelEntry {
    pub id: String,
    pub name: String,
}

/// Models offered by one agent on one account (`GET /models`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ModelOffer {
    pub agent: String,
    pub account: String,
    pub seen: u64,
    pub models: Vec<ModelEntry>,
}

impl From<ModelList> for ModelOffer {
    fn from(m: ModelList) -> Self {
        Self {
            agent: m.agent,
            account: m.account,
            seen: m.seen,
            models: m
                .models
                .into_iter()
                .map(|[id, name]| ModelEntry { id, name })
                .collect(),
        }
    }
}
