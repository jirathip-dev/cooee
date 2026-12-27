use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Member, Queued, RoomTurn};

/// A conversation with one agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thread {
    /// The thread's id: 1 to 64 of `A-Z a-z 0-9 - _` (it names the file).
    pub id: String,
    /// The title shown in the thread list.
    pub title: String,
    /// The messages, oldest first (0.1.0; a chat's rows are its items, in `cooee.db`).
    pub messages: Vec<Message>,
    /// The ACP agent (`shed agents` id).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub agent: String,
    /// The working folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// The provider account its agent runs with, by name (empty: the system default, or no provider's agent; before #48 its label, `System default` for that one).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub account: String,
    /// Its agent profile's id (empty: Plain), fixed for its life.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub profile: String,
    /// The shed terminal's name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub terminal: String,
    /// The model its agent runs on (#553 row 34; empty: the agent's default).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// The effort, as `model`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub effort: String,
    /// Retired (#1291): the machine it ran on; read and ignored.
    #[serde(default, skip_serializing)]
    pub machine: crate::Retired,
    /// The newest item id the owner has seen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<u64>,
    /// The thread was closed: its terminal is killed and removed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// The page's id for the start that made it, so a retried start adopts this thread instead of starting another.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub random_id: String,
    /// Archived: listed apart, under the thread list's archived threads, until restored.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    /// The owner's messages queued during a turn, sent in order as each turn ends.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<Queued>,
    /// A new chat's first message, until its agent has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<First>,
    /// Retired (#1080): a session a tool started; an open one is closed and archived once on start.
    #[serde(default, skip_serializing)]
    pub workflow: crate::Retired,
    /// Sent ahead of the next message after a folder was attached (#86): the agent started again there.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub handover: String,
    /// The mark of the skills its agent was last told of (empty: none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub skills: String,
    /// The newest item when a card's answer, which has no line of its own, started a turn: what is newer is of that turn or a later one.
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub turn_from: u64,
    /// A chat, or a room (#154).
    #[serde(default, skip_serializing_if = "Kind::is_chat")]
    pub kind: Kind,
    /// A room's members, in room order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Member>,
    /// A room's turns still to take on the owner's last message, in order: the first is the one taking it (#155).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub round: Vec<RoomTurn>,
    /// How many member turns the owner's last message has started (at most 6, G2).
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub taken: u8,
    /// When the owner's last message in a room was sent (ms): its round stops 10 minutes on (G2).
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub asked_at: u64,
    /// A member's session: the room it is a member of (hidden from the thread list).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub room: String,
    /// A linked exchange (#156): the thread whose persona asked this one's (`ask_persona`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub asked_by: String,
    /// A handed chat (#802): Chief's chat that handed the owner to this one's agent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub handed_by: String,
    /// Retired (#1037): the agent's open handoff; read and ignored.
    #[serde(default, skip_serializing)]
    pub handoff: crate::Retired,
    /// A setup chat (#270): its persona's brief asks it to interview the owner and write its Character and Instructions, and its `update_persona` saves at once.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub setup: bool,
    /// The routine whose run started it (#75).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine: Option<crate::routines::Mark>,
    /// The agent's last reported session id, which a restart resumes (#613).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub session: String,
    /// The agents that hit a usage limit in it (#76), first capped first, each until it next replies.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capped: Vec<crate::agents::Capped>,
    /// Retired (#1080): what the chat was attached to; read and ignored.
    #[serde(default, skip_serializing)]
    pub attach: crate::Retired,
    /// A past session (#1269): the persona's one chat it was a topic of before; closed and read-only.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub past: String,
    /// Its pushes stay off until this time, in Unix milliseconds (#878; 0: not muted).
    #[serde(default, skip_serializing_if = "crate::is_zero")]
    pub muted: u64,
    /// A member's session: what its agent was given and has not answered yet (#142).
    #[serde(default, skip_serializing_if = "Unanswered::is_empty")]
    pub unanswered: Unanswered,
}

impl Thread {
    /// Whether its mute still holds at `now` (Unix milliseconds).
    #[must_use]
    pub const fn muted_at(&self, now: u64) -> bool {
        self.muted > now
    }

    /// Whether it is the owner's chat with a persona (#1269): not a room's, an asked one's or a setup chat.
    #[must_use]
    pub const fn persona_chat(&self) -> bool {
        matches!(self.kind, Kind::Chat)
            && self.room.is_empty()
            && !self.profile.is_empty()
            && self.asked_by.is_empty()
            && !self.setup
    }
}

/// The messages a room member's agent has not answered yet, as of one shed event.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unanswered {
    /// The newest shed event they count.
    pub seq: u64,
    /// The messages, in the order they were given.
    pub given: Vec<Given>,
}

impl Unanswered {
    const fn is_empty(&self) -> bool {
        self.given.is_empty()
    }
}

/// One message a room member's agent was given.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Given {
    /// Its send's id (empty: a message seen only as it began).
    pub random_id: String,
    /// The whole prompt.
    pub prompt: String,
    /// shed confirmed the send.
    pub sure: bool,
    /// Its turn has begun.
    pub begun: bool,
}

/// A new chat's first message while its agent starts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct First {
    /// The message.
    pub message: Queued,
    /// The approval policy the start runs under, if not the agent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<String>,
    /// The whole prompt of each send of it that may have reached the agent, saved before it goes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tried: Vec<String>,
    /// The whole prompt of each other message sent while it waits: one that is also in `tried` proves nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<String>,
    /// Why the start failed (none: it is still to finish).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

/// What a [`Thread`] is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Chat,
    Room,
}

impl Kind {
    fn is_chat(&self) -> bool {
        *self == Self::Chat
    }
}

/// One message in a thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    /// Who wrote it.
    pub role: Role,
    /// The message text.
    pub text: String,
}

/// The author of a [`Message`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Agent,
}
