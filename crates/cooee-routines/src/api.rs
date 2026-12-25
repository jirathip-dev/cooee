use serde::{Deserialize, Serialize};

pub use cooee_proto::api::*;

use crate::routines::{FAILS, Mode, Paused, Routine, Stall, UNREAD, runtime::Guarded};

/// `GET /routines/guards`: the default cap, each routine as a row, and each paused heartbeat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineGuards {
    /// The default cap: runs a day.
    pub per_day: u32,
    /// The routines.
    pub rows: Vec<GuardRow>,
    /// The paused heartbeats.
    pub beats: Vec<PausedBeat>,
}

/// A routine as Settings › routines shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardRow {
    /// The routine.
    pub routine: Routine,
    /// Its line: when it runs, its kind, its cap and today's tally.
    pub line: String,
    /// Why it is paused (`paused: 3 failed runs`), when it is: it can be resumed.
    pub paused: Option<String>,
    /// Whether it hit its cap today.
    pub capped: bool,
}

/// A paused heartbeat: its persona, and why.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PausedBeat {
    /// The persona's id.
    pub persona: String,
    /// Its name.
    pub name: String,
    /// Why it is paused.
    pub paused: String,
}

/// A cap: runs a day (`POST /routines/cap`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerDay {
    /// The runs a day.
    pub per_day: String,
}

/// Why a routine or heartbeat is paused, in the owner's words.
#[must_use]
pub fn paused_text(why: &Paused) -> String {
    match why {
        Paused::Owner => "paused".to_owned(),
        Paused::ChatGone { .. } => "paused: its chat is gone".to_owned(),
        Paused::Ended(_) => "ended".to_owned(),
        Paused::Stalled { by: Stall::Failing } => format!("paused: {FAILS} failed runs"),
        Paused::Stalled { by: Stall::Unread } => format!("paused: {UNREAD} unread runs"),
    }
}

impl From<&Guarded> for GuardRow {
    fn from(g: &Guarded) -> Self {
        let (r, t) = (&g.routine, g.today);
        let kind = match r.script.as_ref().map(|s| s.mode) {
            Some(Mode::Wake) => " · wake script",
            Some(Mode::Post) => " · post script",
            None => "",
        };
        let cap = g.cap.map_or_else(
            || "no cap: it runs no agent".to_owned(),
            |c| {
                let whose = if r.per_day.is_some() {
                    "its own"
                } else {
                    "default"
                };
                let (ran, idle, capped) = (t.ran, t.idle, t.capped);
                format!(
                    "cap {} ({whose}) · today: ran {ran} · skipped {idle} idle, {capped} capped",
                    c.get()
                )
            },
        );
        let capped = r.paused.is_none() && g.cap.is_some_and(|c| t.capped > 0 || t.ran >= c.get());
        Self {
            line: format!("{}{kind} · {cap}", g.when),
            paused: r.paused.as_ref().map(paused_text),
            capped,
            routine: r.clone(),
        }
    }
}
