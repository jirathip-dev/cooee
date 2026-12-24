use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{File, Tag};
use crate::{Summary, Via, agents::Agent, shed_proto::Applied};

/// `GET /threads/{id}/messages`' query: the slice around an item (none: the newest), how many before and after.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SliceQuery {
    /// The item it centres on (none: the newest).
    #[serde(default)]
    pub around: Option<u64>,
    /// Items before (default 50, at most 500).
    #[serde(default)]
    pub before: Option<usize>,
    /// Items after (default 0, at most 500).
    #[serde(default)]
    pub after: Option<usize>,
}

/// `GET /threads/{id}/events?since=`: the cursor to replay after (`Last-Event-ID` wins).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Since {
    /// The cursor (`<boot>.<rev>`).
    #[serde(default)]
    pub since: Option<String>,
}

/// `POST /threads/{id}/send` and `/queue`: a message keyed `random_id`, its files and where it was typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// The text.
    pub text: String,
    /// Its key: sending again with it adopts the first.
    pub random_id: Tag,
    /// Files sent with it.
    #[serde(default)]
    pub files: Vec<File>,
    /// Where it was typed (a notification's reply, the menu bar).
    #[serde(default)]
    pub via: Option<Via>,
}

/// `POST /threads/{id}/unqueue` and `/steer`: the queued message.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedRef {
    /// Its `random_id`.
    pub random_id: String,
}

/// `POST /threads/{id}/title`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Title {
    /// The new title.
    pub title: String,
}

/// `POST /threads/{id}/archive`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Archive {
    /// Archived or back.
    pub on: bool,
}

/// `POST /threads/{id}/mute`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mute {
    /// Muted until (Unix ms; 0: unmuted).
    pub until: u64,
}

/// `POST /threads/{id}/read`: seen up to `item`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadMark {
    /// The newest item seen.
    pub item: u64,
}

/// `POST /threads/{id}/react`: the owner's `emoji` on `item`, on or off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reaction {
    /// The item.
    pub item: u64,
    /// The emoji.
    pub emoji: String,
    /// Added or removed.
    pub on: bool,
}

/// `GET /search?q=`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Find {
    /// The words.
    pub q: String,
    /// Only this open thread. Filter before applying the message limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
}

/// At most this many hits a search.
pub const HITS: usize = 5;

/// A message a search found: its thread and item, its time (Unix ms), who said it (`owner`, `reply` or the speaker), a snippet of it and each typed word's place in the snippet (character ranges).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    pub thread: String,
    pub item: u64,
    pub at: u64,
    pub who: String,
    pub snippet: String,
    pub marks: Vec<[usize; 2]>,
}

/// `POST /threads/{id}/model`: the model (empty: the default) and, when given, the effort (empty: the default).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelPick {
    /// The model.
    #[serde(default)]
    pub model: String,
    /// The effort; `None` keeps the thread's saved effort.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// `POST /threads/{id}/set`: the session's effort and approval mode (`policy` is the older name), `confirm`ing a restart when one is needed (default yes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSet {
    /// The effort word.
    #[serde(default)]
    pub effort: Option<String>,
    /// The approval mode word.
    #[serde(default)]
    pub mode: Option<String>,
    /// The approval mode word (older name).
    #[serde(default)]
    pub policy: Option<String>,
    /// Restart when the change needs it.
    #[serde(default = "yes")]
    pub confirm: bool,
}

const fn yes() -> bool {
    true
}

/// `POST /threads/{id}/set`'s answer: how it applied, and the effort and mode now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSetReply {
    /// How shed applied it.
    pub applied: Applied,
    /// The effort word now.
    pub effort: String,
    /// The approval mode word now.
    pub mode: String,
}

/// `POST /threads/{id}/folder`: the thread's agent moves to `folder`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attach {
    /// The folder.
    pub folder: PathBuf,
}

/// `POST /threads/{id}/agent`: the thread switches to `agent`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switch {
    /// shed's agent record name.
    pub agent: String,
}

/// `GET /home`: what Home and Sessions list: every thread's row and the personas, each with the unseen items of its chats that aren't archived (legacy `/screens/home`'s `threads` and `personas`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Home {
    /// The threads, as `GET /threads` lists them.
    pub threads: Vec<Summary>,
    /// The personas.
    pub personas: Vec<PersonaRow>,
}

/// A persona on the home list: the persona and how many items its open chats hold unseen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PersonaRow {
    /// The persona.
    #[serde(flatten)]
    pub persona: Agent,
    /// Unseen items across its chats that aren't archived.
    pub unread: usize,
}
