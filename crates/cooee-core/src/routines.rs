//! Routines' shared types (#3 ports the routine book, triggers and guard): the mark a thread carries, the daily cap and the
//! local-time cron that consolidation and heartbeats run on.

mod cron;
mod guard;

use serde::{Deserialize, Serialize};

pub use cron::{Schedule, local, parse_local};
pub use guard::Cap;

/// The routine a thread or message came from, as the list and the chat show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// The routine's id.
    pub id: String,
    /// Its name.
    pub name: String,
}
