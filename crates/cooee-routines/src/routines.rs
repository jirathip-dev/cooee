mod end;
mod file;
mod github;
mod guard;
pub mod heartbeat;
mod make;
mod routine;
pub mod runtime;
mod script;
mod sheet;
mod stall;
#[cfg(test)]
mod tests;
mod webhook;

pub use cooee_proto::routines::{Cap, Edit, Mark, Schedule, local, parse_local};
pub use end::{End, Ended};
pub use file::{Routines, files};
pub use github::{Delivery, Fields, Github, Hooks, Rejected, Skip};
pub use guard::{Change, Held, Tally, Turns, day};
pub use routine::{Ask, Outcome, Past, Paused, Place, Routine, Run, Trigger, Went, Who};
pub use script::{Mode, Script};
pub(crate) use stall::{FAILS, UNREAD};
pub use stall::{Stall, Streak};
pub use webhook::{Inbound, Webhook};

/// How many routines there may be.
pub const MAX: usize = 50;

/// How many past runs each routine keeps.
pub const RUNS: usize = 10;

/// How many times an event may run one routine in an hour.
pub const RATE: usize = 6;

const HOUR: u64 = 3_600_000;

const KEEP: u64 = 96 * HOUR;

const RETRY: u64 = 10 * 60 * 1000;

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
