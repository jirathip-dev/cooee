//! The wire protocol (#4): the typed request, response and event payloads `cooee-server` serves over `/api/v1/*`
//! and its SSE streams, and the one [`codec`] they cross the network through. Clients (`cooee-ffi`, `cooee-desktop`)
//! decode these same structs; nothing here is a screen or a UI tree.

mod agent;
mod alive;
mod chat;
pub mod codec;
mod connectors;
mod devices;
mod folders;
mod pairing;
mod persona_rules;
mod personas;
mod rooms;
mod routines;
mod secrets;
mod signins;
mod status;
mod stream;
mod terminals;
mod threads;
mod turns;
mod upkeep;

pub use agent::{AgentAsk, PersonaUpdate, SecretAsk, SkillProposal};
pub use alive::{Activity, Alive, Feel, Haptic, StateRow, Tally};
pub use chat::{
    Archive, Attach, Find, Home, Message, ModelPick, Mute, PersonaRow, QueuedRef, Reaction,
    ReadMark, SessionSet, SessionSetReply, Since, SliceQuery, Switch, Title,
};
pub use codec::{CodecError, decode, encode};
pub use connectors::{
    AccountRow, ConnectorAdd, ConnectorAdded, ConnectorRow, ConnectorSignIn, ConnectorsSheet,
    FlowState, OwnerClient, Piped, SignInStart, TokenPaste, ToolsRow,
};
pub use devices::{
    ActivityToken, ApnsToken, DeviceRef, DeviceRename, DeviceRow, PairInfo, PairRequest,
};
pub use folders::{Browse, Listing, NewFolder, Root};
pub use pairing::{
    Challenge, ClaimRef, ClaimState, PairAnswer, PairAsked, PairCode, PairOutcome, PasskeyRef,
    PasskeyRow, Said,
};
pub use persona_rules::{
    AsksMode, FetchedSkill, NewRule, RuleRow, SkillDraft, SkillEntry, SkillLink,
};
pub use personas::{
    AgentRow, GapRow, ModelList, NoteText, PersonaPanel, RoutineRow, SkillName, SkillRow, Teach,
    TeachAsk,
};
pub use rooms::{NewRoom, RoomAsk, RoomStop, Seat};
pub use routines::{
    GuardRow, PausedBeat, PerDay, RoutineDraft, RoutineForm, RoutineGuards, paused_text,
};
pub use secrets::{SecretCall, SecretList, SecretValue};
pub use signins::{AccountRef, LoginCode, LoginStart, SignIn, WARN_PCT};
pub use status::{Health, Status};
pub use stream::{Empty, StreamEvent, TextChunk};
pub use terminals::{
    TerminalInput, TerminalKeys, TerminalLine, TerminalNamed, TerminalResize, TerminalScreen,
    TerminalShell, TerminalUpdate,
};
pub use threads::{Created, Pending, Slice};
pub use turns::{Approve, File, Start, Tag};
pub use upkeep::{ChiefAsk, Pruned, Timing};
