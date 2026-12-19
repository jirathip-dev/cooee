//! A routine's types: its trigger, place, pause, runs and the asks that make and edit it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Cap, Ended, Github, Schedule, Script, Skip, Stall, Streak, Webhook};

/// A routine: when it runs, where it posts and what it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Routine {
    /// `r-<stamp>`, never reused.
    pub id: String,
    /// 1 to 60 characters.
    pub name: String,
    /// When it runs.
    pub trigger: Trigger,
    /// Where each run posts.
    pub place: Place,
    /// What each run says: see [`Routine::text`]; empty for a script routine.
    pub prompt: String,
    /// The command a script routine runs instead of an agent turn (#691).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<Script>,
    /// Why it doesn't run, if it doesn't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused: Option<Paused>,
    /// When it ends (Unix ms): no run at or after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<u64>,
    /// Its own runs-a-day cap (#690); none: the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_day: Option<Cap>,
    /// The thread whose agent made it.
    pub made_in: String,
    /// When, in Unix ms: its first due time is after this.
    pub made_at: u64,
    /// The newest due time already run (ms): the "once per due time" record.
    #[serde(default)]
    pub last_due: u64,
    /// Its last run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<Run>,
    /// When events ran it in the last hour (ms), for [`RATE`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent: Vec<u64>,
    /// Its last signed POST (ms), for a webhook's silence rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heard: Option<u64>,
    /// Its silence alert went out, and no signed POST came since.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
    /// Its failed and unread runs in a row (#897).
    #[serde(default, skip_serializing_if = "Streak::is_empty")]
    pub streak: Streak,
}

/// When a routine runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    Schedule(Schedule),
    Github(Github),
    Webhook(Webhook),
    Mail(String),
}

/// Where a routine's runs post.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "in", rename_all = "snake_case")]
pub enum Place {
    Chat { thread: String },
    NewThread { who: Who },
}

/// How a `new_thread` run starts: the making chat's agent, account, profile or persona, folder, model and effort.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Who {
    /// The agent.
    pub agent: String,
    /// The account.
    pub account: String,
    /// The profile's or persona's id (empty: Plain).
    pub profile: String,
    /// The folder (empty: a scratch folder).
    pub folder: PathBuf,
    /// The model.
    pub model: String,
    /// The effort.
    pub effort: String,
}

/// Why a routine is paused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum Paused {
    Owner,
    ChatGone { thread: String },
    Ended(Ended),
    Stalled { by: Stall },
}

/// A routine's run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    /// When, in Unix ms.
    pub at: u64,
    /// Its key, the hub's `random_id`: a run again with it adopts the first.
    pub key: String,
    /// How it went.
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// How a run went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    Ran { thread: String },
    Failed { why: String },
    Skipped { why: Skip },
}

/// `create_routine`'s arguments: `when`, `github` or `webhook`, and a prompt or a script.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    /// The name.
    pub name: String,
    /// The cron.
    pub when: Option<String>,
    /// The GitHub events.
    pub github: Option<Github>,
    /// The signed POST.
    pub webhook: Option<Webhook>,
    /// Mail arriving at the making chat's persona.
    #[serde(default)]
    pub mail: bool,
    /// The prompt, but for a script routine.
    #[serde(default)]
    pub prompt: String,
    /// The script run instead of an agent turn.
    #[serde(default)]
    pub script: Option<Script>,
    /// `chat` (default) or `new_thread`.
    #[serde(default)]
    pub place: String,
    /// When it ends, local `YYYY-MM-DD HH:MM`; none: never.
    #[serde(default)]
    pub until: Option<String>,
}

/// Settings › routines' edit: each field given is changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    /// A new name.
    pub name: Option<String>,
    /// A new cron.
    pub when: Option<String>,
    /// A new prompt.
    pub prompt: Option<String>,
    /// Pause, or resume.
    pub paused: Option<bool>,
    /// Its own cap: a number sets it, empty clears it.
    pub per_day: Option<String>,
}
