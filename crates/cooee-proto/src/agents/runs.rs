use serde::{Deserialize, Serialize};

use crate::routines::{Cap, Schedule};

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
    pub per_day: Option<Cap>,
}

impl Heartbeat {
    /// The runs a local day when `per_day` is unset.
    pub const PER_DAY: Cap = Cap(4);

    /// When it runs: `when`, else hourly on the hour.
    #[must_use]
    pub fn schedule(&self) -> Option<Schedule> {
        self.when
            .clone()
            .or_else(|| Schedule::parse("0 * * * *").ok())
    }
}
