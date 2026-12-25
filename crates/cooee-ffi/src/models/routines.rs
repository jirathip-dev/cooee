use cooee_proto::api::{
    Happening, PastRun, Repeat, RoutineDraft, RoutineFault, RoutineField, RoutineRow, RoutineSheet,
    Weekday,
};

const HEARTBEAT: &str = "heartbeat";

/// One routine or heartbeat row in the persona panel.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RoutineItem {
    pub id: String,
    pub name: String,
    pub when: String,
    pub on: bool,
    pub url: Option<String>,
    pub next: Option<String>,
    /// Whether it has a sheet: a bot's heartbeat has none.
    pub opens: bool,
}

impl From<RoutineRow> for RoutineItem {
    fn from(r: RoutineRow) -> Self {
        Self {
            opens: r.id != HEARTBEAT,
            id: r.id,
            name: r.name,
            when: r.when,
            on: r.on,
            url: r.url,
            next: r.next,
        }
    }
}

#[uniffi::remote(Enum)]
pub enum Repeat {
    EveryDay,
    Weekly,
    EveryFewHours,
    Once,
    Custom,
}

#[uniffi::remote(Enum)]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

#[uniffi::remote(Enum)]
pub enum Happening {
    Webhook,
    Github,
    Mail,
}

#[uniffi::remote(Enum)]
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

#[uniffi::remote(Record)]
pub struct RoutineFault {
    pub field: Option<RoutineField>,
    pub why: String,
}

#[uniffi::remote(Record)]
pub struct RoutineDraft {
    pub name: String,
    pub agent: String,
    pub prompt: String,
    pub script: bool,
    pub event: Option<Happening>,
    pub repeat: Repeat,
    pub time: String,
    pub days: Vec<Weekday>,
    pub date: String,
    pub hours: u8,
    pub cron: String,
    pub repo: String,
    pub events: String,
}

#[uniffi::remote(Record)]
pub struct PastRun {
    pub when: String,
    pub said: String,
    pub failed: bool,
}

#[uniffi::remote(Record)]
pub struct RoutineSheet {
    pub id: String,
    pub draft: RoutineDraft,
    pub on: bool,
    pub next: String,
    pub runs: Vec<PastRun>,
    pub url: Option<String>,
    pub offers: Vec<Happening>,
}

/// Every wrong value of `draft` a client can tell, in the sheet's order.
#[uniffi::export]
#[must_use]
pub fn routine_faults(draft: &RoutineDraft) -> Vec<RoutineFault> {
    draft.faults()
}

/// The field and the reason in the server's refusal `text`.
#[uniffi::export]
#[must_use]
pub fn routine_refusal(text: &str) -> RoutineFault {
    RoutineFault::read(text)
}

/// The hours between runs a few-hourly routine may pick.
#[uniffi::export]
#[must_use]
pub fn routine_hours() -> Vec<u8> {
    RoutineDraft::HOURS.to_vec()
}

/// `repeat`'s name in the sheet.
#[uniffi::export]
#[must_use]
pub fn repeat_label(repeat: Repeat) -> String {
    repeat.label().to_owned()
}

/// `day`'s short name.
#[uniffi::export]
#[must_use]
pub fn weekday_label(day: Weekday) -> String {
    day.label().to_owned()
}

/// `event`'s name in the sheet.
#[uniffi::export]
#[must_use]
pub fn happening_label(event: Happening) -> String {
    event.label().to_owned()
}
