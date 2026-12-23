//! cooee's threads: a chat's log folded from shed's events ([`Chat`]), its SQLite store with the month archives,
//! history search over it, and the timings log.

#![forbid(unsafe_code)]

pub mod chat;
pub mod history;
pub mod perf;
mod retention;
#[cfg(test)]
#[path = "../../cooee-base/src/scratch.rs"]
mod scratch;
mod store;

#[cfg(test)]
use cooee_base::runner;
use cooee_base::{clock, note, redact, sync_dir, sync_file, write_private};
use cooee_proto::{
    Answer, Body, ChatCard, Item, Retired, action, agents, is_zero, routines, shed_proto, storage,
};
#[cfg(test)]
use cooee_proto::{CardKind, env_var};

pub use chat::{Change, Chat};
pub use retention::History;
pub use store::{Kind, Member, Message, Queued, Reason, Role, RoomTurn, Store, StoreError, Thread};
