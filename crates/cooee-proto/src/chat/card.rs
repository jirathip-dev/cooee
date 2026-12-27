use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

/// An approval's answer and a card's form (#553 rows 30–33); every field is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    /// Who answered: the device's label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// When it was answered, in Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered: Option<u64>,
    /// `config` (a diff to apply or discard), `secret` (a masked value), `thread` (pick a thread) or `run-card` (a herdsman run card's command to approve or deny); none: choices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    /// A config card's diff, a secret card's name, or a run card's command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Its line once settled (`applied, doctor ✓`), or why it can't be answered (`stale: …`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// The owner's text sent with a deny (#351): the agent's next message, shown under the denial.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// A persona harness request's kind of action (#503).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<crate::action::Kind>,
    /// Where a persona's action runs: its space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The agent's own reason for a persona's action, as its harness sent it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// What a persona's action reaches and how its call went.
    #[serde(flatten)]
    pub reach: Box<Reach>,
    /// The harness request behind a persona's three-button card, kept so a restart can still answer it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<Box<crate::rules::Asked>>,
}

/// What a persona's action reaches: its paths, its tool call and how that went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reach {
    /// The paths the action names: ACP's `locations` (#924).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    /// The folder its command runs in, when that isn't its space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs_in: Option<String>,
    /// Whether its edit deletes or moves the file; none: it changes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<crate::action::Op>,
    /// The tool call the card answers: ACP's `toolCallId` (#925).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
    /// Shed's request id of an approval with no `request`, so an answer reaches the one it was given to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<String>,
    /// How that tool call went, from its row (#925).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ran: Option<Ran>,
}

/// The tool row of a persona card's call: its item, its status and when it ended.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ran {
    /// The tool row's item id.
    pub row: u64,
    /// ACP's status: `pending`, `in_progress`, `completed` or `failed`.
    pub status: String,
    /// When it ended, in Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<u64>,
    /// The call's exit code, when shed's event carries one (#1332).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<i32>,
}

impl Card {
    /// Shed's id of the request it asks for; without one, an answer could reach another request.
    #[must_use]
    pub fn request_id(&self) -> Option<&str> {
        let own = self.request.as_deref().map(|a| a.id.as_str());
        own.or(self.reach.ask.as_deref())
            .filter(|id| !id.is_empty())
    }

    /// Whether a persona's action names a path or runs in a folder outside its space (#924, #926).
    #[must_use]
    pub fn outside(&self) -> bool {
        let Some(space) = self.folder.as_deref().map(Path::new) else {
            return false;
        };
        let mut paths = self.reach.paths.iter().chain(&self.reach.runs_in);
        paths.any(|p| leaves(Path::new(p), space))
    }
}

pub(super) fn leaves(path: &Path, space: &Path) -> bool {
    path.components().any(|c| c == Component::ParentDir)
        || (path.is_absolute() && !path.starts_with(space))
}
