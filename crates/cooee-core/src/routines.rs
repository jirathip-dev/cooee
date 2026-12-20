//! Routines (#3): the routine book and its file, schedules, GitHub and webhook triggers, scripts, the daily cap and the
//! stall guard; [`runtime`] runs them on a host, and [`heartbeat`] reads a heartbeat run's end.

mod cron;
mod end;
mod file;
mod github;
mod guard;
pub mod heartbeat;
mod make;
mod routine;
pub mod runtime;
mod script;
mod stall;
#[cfg(test)]
mod tests;
mod webhook;

use serde::{Deserialize, Serialize};

pub(crate) use cron::parse_local;
pub use cron::{Schedule, local};
pub use end::{End, Ended};
pub use file::{Routines, files};
pub use github::{Delivery, Fields, Github, Hooks, Rejected, Skip};
pub use guard::{Cap, Change, Held, Tally, Turns, day};
pub use routine::{Ask, Edit, Outcome, Paused, Place, Routine, Run, Trigger, Who};
pub use script::{Mode, Script};
pub(crate) use stall::{FAILS, UNREAD};
pub use stall::{Stall, Streak};
pub use webhook::{Inbound, Webhook};

/// How many routines there may be.
pub const MAX: usize = 50;

/// How many times an event may run one routine in an hour.
pub const RATE: usize = 6;

const HOUR: u64 = 3_600_000;

const KEEP: u64 = 96 * HOUR;

/// How long a webhook POST with no `Idempotency-Key` is deduped by its body: long enough for a sender's retry, short
/// enough that the same alert sent again later (`{"status":"down"}`) runs again.
const RETRY: u64 = 10 * 60 * 1000;

/// The routine a thread or message came from, as the list and the chat show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// The routine's id.
    pub id: String,
    /// Its name.
    pub name: String,
}

/// The routines and the deliveries seen.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Book {
    /// The routines.
    pub routines: Vec<Routine>,
    /// The default runs-a-day cap (#690).
    pub per_day: Option<Cap>,
    /// Each delivery's guid seen, by the hook or the catch-up, and when (ms).
    pub seen: Vec<(String, u64)>,
}

impl Book {
    /// Records delivery `guid` seen at `now`, forgetting those older than four days: whether it is new.
    pub fn see(&mut self, guid: &str, now: u64) -> bool {
        self.see_for(guid, now, KEEP)
    }

    /// Records delivery `guid` seen at `now`, as [`Book::see`], but new again once its last sighting is `keep` ms old.
    pub fn see_for(&mut self, guid: &str, now: u64, keep: u64) -> bool {
        self.seen.retain(|(_, at)| now.saturating_sub(*at) < KEEP);
        let new = !self
            .seen
            .iter()
            .any(|(g, at)| g == guid && now.saturating_sub(*at) < keep);
        if new {
            self.seen.retain(|(g, _)| g != guid);
            self.seen.push((guid.to_owned(), now));
        }
        new
    }
}
