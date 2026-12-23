//! The typed values Swift sees. Each comes from `cooee-core`'s own wire type: the plain ones are `UniFFI` `remote`
//! declarations of the core type itself, the rest small records made from it (`UniFFI` has no `usize`, and the card
//! tree's shed types stay in Rust until the chat UI types them).

mod body;
mod card;
mod events;
mod home;
mod page;
mod panel;
mod rules;
mod settings;
mod surfaces;

pub use body::{ItemBody, ToolStatus};
pub use card::{AskCard, AskKind, AskOption, CardOption, CardView, ChartSeries, FormField};
pub use events::{
    ChatItem, ContextUse, QueuedMessage, Reaction, RoomAskEvent, StreamEvent, TurnState,
};
pub use home::{PersonaCard, PinnedBird, SessionRow, Sessions, Tone, mood};
pub use page::ThreadPage;
pub use panel::{
    AgentGap, AgentOption, ConnectorPick, MemoryNote, ModelEntry, ModelOffer, PersonaDetail,
    PersonaPanelData, RoutineItem, SkillItem, TeachAction,
};
pub use rules::{
    AsksModeKind, NewRuleInput, RuleEffectKind, RuleItem, TerminalLineInfo, TerminalScreenInfo,
    TerminalShellInfo, TerminalUpdateInfo,
};
pub use settings::{
    AccountState, ConnectorAccountInfo, ConnectorFlowInfo, ConnectorInfo, ConnectorSignInInfo,
    ConnectorToolsInfo, ConnectorsData, DeviceInfo, LoginScreen, PairAskInfo, PairCodeInfo,
    PasskeyInfo, SignInRow, UsageWindow,
};
pub use surfaces::{ApnsEnvironment, GlanceItem, GlanceOption, GlanceOverview, GlancePending};

use cooee_proto::action::Kind;
use cooee_proto::api::{self, Challenge, Health, PairAsked, Status};
use cooee_proto::pairing::{Assertion, NewPasskey};
use cooee_proto::shed_proto::{Capabilities, Policy};
use cooee_proto::{BirdMood, BirdSpecies, ChartKind, PersonaBird, Reason, RoomTurn};

/// A paired server: where it is and the token its cookie carries (the legacy `Server`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Server {
    /// Its address, `https://mac.tailnet.example:4747` (the API lives under `/api/v1`).
    pub url: String,
    /// The `cooee` cookie's token; `None` until paired.
    pub token: Option<String>,
}

/// How a thread's stream is doing (the legacy `Sync`): `Live` again after a drop, `Reconnecting` while the server
/// can't be reached, `Offline` while this device has no network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ConnectionState {
    Live,
    Reconnecting,
    Offline,
}

/// What a typed code did (`POST /pair`). `Paired` carries the token the server set as its cookie.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum PairResult {
    Paired {
        token: String,
    },
    /// Wrong: `left` tries this minute.
    Wrong {
        left: u32,
    },
    /// No code is open: run `cooee pair` again.
    Expired,
    /// Too many tries from this address: wait `wait` seconds.
    Limited {
        wait: u64,
    },
}

impl PairResult {
    /// The outcome the server sent, with the token from its `Set-Cookie` when it paired.
    pub(crate) fn new(outcome: &api::PairOutcome, token: Option<String>) -> Self {
        match outcome {
            api::PairOutcome::Paired => Self::Paired {
                token: token.unwrap_or_default(),
            },
            api::PairOutcome::Wrong { left } => Self::Wrong {
                left: u32::try_from(*left).unwrap_or(u32::MAX),
            },
            api::PairOutcome::Expired => Self::Expired,
            api::PairOutcome::Limited { wait } => Self::Limited { wait: *wait },
        }
    }
}

/// A new device's request as `POST /pair/claim` answers it. `Paired` carries the token.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ClaimResult {
    Paired {
        token: String,
    },
    /// Not answered yet: ask again soon.
    Waiting,
    /// Declined by the device named `by`.
    Declined {
        by: String,
    },
    /// The request ran out: ask again.
    Gone,
}

impl ClaimResult {
    pub(crate) fn new(state: api::ClaimState, token: Option<String>) -> Self {
        match state {
            api::ClaimState::Paired => Self::Paired {
                token: token.unwrap_or_default(),
            },
            api::ClaimState::Waiting => Self::Waiting,
            api::ClaimState::Declined { by } => Self::Declined { by },
            api::ClaimState::Gone => Self::Gone,
        }
    }
}

#[uniffi::remote(Record)]
pub struct Health {
    pub ok: bool,
    pub version: String,
}

#[uniffi::remote(Record)]
pub struct Status {
    pub service: String,
    pub ok: bool,
    pub version: String,
    pub started: u64,
    pub started_at: String,
    pub status: String,
    pub message: String,
    pub now: u64,
    pub paired: bool,
    pub crashed: u64,
}

#[uniffi::remote(Record)]
pub struct PairAsked {
    pub word: String,
    pub claim: String,
}

#[uniffi::remote(Record)]
pub struct Challenge {
    pub challenge: String,
    pub ids: Vec<String>,
}

#[uniffi::remote(Record)]
pub struct NewPasskey {
    pub id: String,
    pub key: String,
    pub client: String,
    pub auth: String,
}

#[uniffi::remote(Record)]
pub struct Assertion {
    pub id: String,
    pub client: String,
    pub auth: String,
    pub sig: String,
}

#[uniffi::remote(Enum)]
pub enum BirdSpecies {
    Galah,
    Budgie,
    Cockatoo,
    Wren,
    Kookaburra,
    Magpie,
    Rosella,
    Lorikeet,
}

#[uniffi::remote(Enum)]
pub enum BirdMood {
    Idle,
    Thinking,
    Working,
    Speaking,
    NeedsYou,
    Sleeping,
}

/// A persona's bird (`cooee_proto::PersonaBird`).
#[uniffi::remote(Record)]
pub struct PersonaBird {
    pub species: BirdSpecies,
    pub colorway: u8,
}

/// The kind of action a tool row draws.
#[uniffi::remote(Enum)]
pub enum Kind {
    Read,
    Edit,
    Run,
    Search,
    Fetch,
    Tool,
    Other,
}

/// How a chart card draws.
#[uniffi::remote(Enum)]
pub enum ChartKind {
    Bar,
    Line,
    Pie,
}

#[uniffi::remote(Enum)]
pub enum Reason {
    Mention,
    Round,
    Chained,
}

#[uniffi::remote(Record)]
pub struct RoomTurn {
    pub member: String,
    pub reason: Reason,
}

/// What a session's agent can do (shed's own type): absent is unknown, never `false`.
#[uniffi::remote(Record)]
pub struct Capabilities {
    pub images: Option<bool>,
    pub audio: Option<bool>,
    pub embedded_context: Option<bool>,
    pub resume: Option<bool>,
    pub fork: Option<bool>,
    pub close: Option<bool>,
    pub steer: Option<bool>,
    pub mode: Option<bool>,
    pub effort: Option<bool>,
    pub model: Option<bool>,
    pub compact: Option<bool>,
    pub mcp: Option<bool>,
    pub mcp_http: Option<bool>,
    pub mcp_sse: Option<bool>,
}

/// How the session answers the agent's permission requests (shed's own type).
#[uniffi::remote(Enum)]
pub enum Policy {
    Allow,
    Deny,
    Ask,
    Judge,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paired_outcome_carries_the_cookie_token_and_counts_fit() {
        let paired = PairResult::new(&api::PairOutcome::Paired, Some("t".into()));
        assert_eq!(paired, PairResult::Paired { token: "t".into() });
        let wrong = PairResult::new(&api::PairOutcome::Wrong { left: usize::MAX }, None);
        assert_eq!(wrong, PairResult::Wrong { left: u32::MAX });
        let declined = ClaimResult::new(api::ClaimState::Declined { by: "Mac".into() }, None);
        assert_eq!(declined, ClaimResult::Declined { by: "Mac".into() });
    }
}
