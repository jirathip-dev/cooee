use serde::{Deserialize, Serialize};

/// How often a routine on a schedule runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    #[default]
    EveryDay,
    Weekly,
    EveryFewHours,
    Once,
    Custom,
}

/// A day of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

/// What a routine waits for when it has no schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Happening {
    Webhook,
    Github,
    Mail,
}

/// `POST /threads/{id}/routine`, and the part of a [`RoutineSheet`] the owner edits: only the fields of its `event` or `repeat` count.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutineDraft {
    /// Its name.
    pub name: String,
    /// The id of the persona it runs as.
    pub agent: String,
    /// What it does each time.
    pub prompt: String,
    /// Whether `prompt` is a script, which only an agent's proposal changes.
    pub script: bool,
    /// What it waits for; none: it runs on a schedule.
    pub event: Option<Happening>,
    /// How often it runs.
    pub repeat: Repeat,
    /// When it runs on the Mac's clock, `7:30`; a few-hourly one's first time.
    pub time: String,
    /// A weekly one's days.
    pub days: Vec<Weekday>,
    /// A once one's date, `YYYY-MM-DD`.
    pub date: String,
    /// A few-hourly one's hours between runs.
    pub hours: u8,
    /// A custom one's five-field cron.
    pub cron: String,
    /// A GitHub one's repository, `owner/name`.
    pub repo: String,
    /// A GitHub one's events, separated by commas: `pull_request.opened, push`.
    pub events: String,
}

/// `PUT /routines/{id}`: what the sheet shows, saved whole.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineSave {
    /// The routine.
    pub draft: RoutineDraft,
    /// Whether it runs.
    pub on: bool,
}

/// A past run as the sheet lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PastRun {
    /// When, on the Mac's clock: `Today 7:30`.
    pub when: String,
    /// How it went: `Done`, `Running`, or `Failed:` and why.
    pub said: String,
    /// Whether it failed.
    pub failed: bool,
}

/// `GET /routines/{id}`, and `GET /threads/{id}/routine` for a new one: everything the routine sheet shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineSheet {
    /// Its id; empty for a new one.
    pub id: String,
    /// What the owner edits.
    pub draft: RoutineDraft,
    /// Whether it runs.
    pub on: bool,
    /// The line under its name: `next run tomorrow at 7:30`.
    pub next: String,
    /// Its last runs, newest first.
    pub runs: Vec<PastRun>,
    /// A webhook one's address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// What this Mac can wait for; empty until `[hooks]` is set up.
    pub offers: Vec<Happening>,
}

/// `GET /routines/{id}/key`: the key a webhook routine's sender signs with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineKey {
    /// The key.
    pub key: String,
}

/// The field of the sheet a [`RoutineFault`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutineField {
    Name,
    Event,
    Repeat,
    Time,
    Days,
    Date,
    Repo,
    Events,
    Prompt,
}

/// A wrong value: the field it is in (none: the whole routine) and why, a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineFault {
    pub field: Option<RoutineField>,
    pub why: String,
}
