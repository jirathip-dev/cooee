use std::fs;

use serde::{Deserialize, Serialize};

use super::Home;
use crate::routines::Schedule;

/// The consolidation routine's mark on its runs (#219), and its watermark's key with the persona's id after a `-`.
pub const CONSOLIDATE: &str = "consolidate";

/// What a consolidation run is told (#219).
pub(crate) const CONSOLIDATION: &str = "This is your consolidation run. Call history once with no arguments: it gives what \
was said since the last run. Write a short factual summary with remember scope log. Then propose changes to your notes with remember, preferring to replace or merge a note \
over adding one, and a skill with skill propose only for something done at least twice. Each is a card the owner \
approves; nothing is saved before. Stop after this one pass.";

/// A persona's consolidation routine (#219): at `when` (nightly 03:00) a run proposes notes and skills from its history; on unless set off (#907).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Consolidate {
    /// Days of work logs to retain, including today.
    pub log_days: u16,
    /// Switched on.
    pub on: bool,
    /// A 5-field cron in the Mac's local time (none: nightly).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<Schedule>,
    /// Its model (empty: the provider's cheapest).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// Its effort (empty: the provider's lowest).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub effort: String,
}

impl Default for Consolidate {
    fn default() -> Self {
        Self {
            log_days: 30,
            on: true,
            when: None,
            model: String::new(),
            effort: String::new(),
        }
    }
}

impl Consolidate {
    /// When it runs: `when`, else nightly at 03:00.
    #[must_use]
    pub fn schedule(&self) -> Option<Schedule> {
        self.when
            .clone()
            .or_else(|| Schedule::parse("0 3 * * *").ok())
    }
}

/// The heartbeat's mark on its runs (#498), and its watermark's key with the persona's id after a `-`.
pub const HEARTBEAT: &str = "heartbeat";

/// What a heartbeat run is told (#498), its notify rule and what is new after it.
pub(crate) const BEAT: &str = "This is your heartbeat run. Below is what is new in your threads and your routines' results \
since the last run; look at your attached connectors too where they bear on it. Decide in this one pass and act on \
nothing: anything you would do waits on a card the owner answers. End your reply with one last line: NOTIFY when \
what you found matches the owner's notify rule, else SILENT: and why.";

/// A persona's heartbeat (#498): at `when` (hourly), at most `per_day` a day, a run looks at what is new.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Heartbeat {
    /// Switched on.
    pub on: bool,
    /// A 5-field cron in the Mac's local time (none: hourly).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<Schedule>,
    /// Its model (empty: the provider's cheapest).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// Its effort (empty: the provider's lowest).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub effort: String,
    /// At most this many runs a local day.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub per_day: Option<crate::routines::Cap>,
}

impl Heartbeat {
    /// The runs a local day when `per_day` is unset.
    pub(crate) const PER_DAY: crate::routines::Cap = crate::routines::Cap(4);

    /// When it runs: `when`, else hourly on the hour.
    #[must_use]
    pub fn schedule(&self) -> Option<Schedule> {
        self.when
            .clone()
            .or_else(|| Schedule::parse("0 * * * *").ok())
    }
}

/// The owner's notify rule for persona `home` (#498): `notify.md`, trimmed; empty until the owner writes one.
#[must_use]
pub fn notify(home: &Home) -> String {
    fs::read_to_string(home.path().join("notify.md"))
        .unwrap_or_default()
        .trim()
        .to_owned()
}
