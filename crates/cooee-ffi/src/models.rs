mod body;
mod bot;
mod card;
mod clock;
mod connectors;
mod devices;
mod events;
mod failure;
mod file;
mod home;
mod memory;
mod page;
mod panel;
mod routines;
mod rules;
mod signins;
mod skills;
mod surfaces;

pub use body::{ItemBody, ToolStatus, step_phrase};
pub use bot::{
    BirdChoice, BirdChoices, BotDraft, BotSheet, ModelPlan, bird_choices, bot_ready,
    effort_choices, effort_label, has_model, model_label, pick_model,
};
pub use card::{AskCard, AskOption, CardAnswer, CardOption, CardView, ChartSeries, FormField};
pub use clock::{DeviceClock, day_line, row_time};
pub use connectors::{
    BotAccount, BotConnector, BotTool, ConnectorAccountInfo, ConnectorFlowInfo, ConnectorInfo,
    ConnectorLine, ConnectorPick, ConnectorSignInInfo, ConnectorToolsInfo, ConnectorsData,
    PickChange, bot_connectors, connector_account_label, connector_from, connector_line,
    connector_sign_out_says, picked,
};
pub use devices::{DeviceInfo, PairAskInfo, PairCodeInfo, PasskeyInfo};
pub use events::{
    ChatItem, ContextUse, QueuedMessage, Reaction, RoomAskEvent, StreamEvent, TurnState,
};
pub use failure::{ChatFailure, chat_failure};
pub use file::{ChatFile, file_from, own_file, sealed_page, text_page};
pub use home::{
    ChatAbout, PersonaCard, PinnedBird, Seated, SessionRow, Sessions, Tone, mention_parts, mood,
};
pub use memory::{MemoryNote, note_origin};
pub use page::ThreadPage;
pub use panel::{AgentGap, AgentOption, ModelEntry, ModelOffer, PersonaDetail, PersonaPanelData};
pub use routines::{
    RoutineItem, happening_label, repeat_label, routine_faults, routine_hours, routine_refusal,
    weekday_label,
};
pub use rules::{AsksModeKind, NewRuleInput, RuleEffectKind, RuleItem};
pub use signins::{AccountState, LoginScreen, SignInRow, login_opening};
pub use skills::{LinkedSkill, SkillItem, TeachAction, skill_draft, skill_title};
pub use surfaces::{ApnsEnvironment, GlanceItem, GlanceOption, GlanceOverview, GlancePending};

use cooee_proto::action::Kind;
use cooee_proto::agents::Style;
use cooee_proto::agents::route::WhoCanMessage;
use cooee_proto::api::{self, Challenge, Health, PairAsked, Status};
use cooee_proto::pairing::{Assertion, NewPasskey};
use cooee_proto::shed_proto::{Capabilities, Policy};
use cooee_proto::{
    BirdMood, BirdSpecies, ChartKind, Detail, Ending, FileKind, Folded, PersonaBird, Reason,
    RoomTurn,
};

/// A paired server: where it is and the token its cookie carries (the legacy `Server`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Server {
    /// Its address, `https://mac.tailnet.example:4747` (the API lives under `/api/v1`).
    pub url: String,
    /// The `cooee` cookie's token; `None` until paired.
    pub token: Option<String>,
}

/// How a thread's stream is doing (the legacy `Sync`): `Live` again after a drop, `Reconnecting` while the server can't be reached, `Offline` while this device has no network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ConnectionState {
    Live,
    Reconnecting,
    Offline,
}

/// What a typed code did (`POST /pair`). `Paired` carries the token the server set as its cookie.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum PairResult {
    Paired { token: String },
    Wrong { left: u32 },
    Expired,
    Limited { wait: u64 },
}

impl PairResult {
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
    Paired { token: String },
    Waiting,
    Declined { by: String },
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
pub enum FileKind {
    Page,
    Pdf,
    Image,
    Text,
    Office,
    Other,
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

/// How a persona's chat reads.
#[uniffi::remote(Enum)]
pub enum Style {
    Chat,
    Detailed,
}

/// Who may ask a persona: any persona, only Chief, or none.
#[uniffi::remote(Enum)]
pub enum WhoCanMessage {
    Anyone,
    Chief,
    Nobody,
}

/// How a chart card draws.
#[uniffi::remote(Enum)]
pub enum ChartKind {
    Bar,
    Line,
    Pie,
}

/// A line under a card's title: words, or text to show exactly as it is.
#[uniffi::remote(Enum)]
pub enum Detail {
    Say(String),
    Code(String),
}

/// How an answered card ended.
#[uniffi::remote(Enum)]
pub enum Ending {
    Done,
    Denied,
    Failed,
}

/// The line an answered card folds to.
#[uniffi::remote(Record)]
pub struct Folded {
    pub text: String,
    pub ending: Ending,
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
    pub doing: String,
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
