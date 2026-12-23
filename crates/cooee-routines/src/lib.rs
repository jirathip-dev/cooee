#![forbid(unsafe_code)]

pub mod api;
pub mod history;
pub mod ops;
pub mod routines;
#[cfg(test)]
#[path = "../../cooee-base/src/scratch.rs"]
mod scratch;

use cooee_agents::{agents, mail, memory};
use cooee_auth::secrets;
use cooee_base::{clock, disk, group, note, runner, sha256, toml_text, write_private};
#[cfg(test)]
use cooee_proto::Item;
use cooee_proto::{Body, Turn, env_var};
use cooee_store::{Chat, Thread};
