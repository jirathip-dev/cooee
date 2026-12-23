//! What runs a persona: its folder, memory, rules, skills and mailbox, and shed's side of it: the client, the
//! providers, their accounts and models.

#![forbid(unsafe_code)]

pub mod agents;
pub mod logins;
pub mod mail;
pub mod memory;
pub mod models;
pub mod provider;
mod providers;
pub mod rules;
#[cfg(test)]
#[path = "../../cooee-base/src/scratch.rs"]
mod scratch;
mod shed;
pub mod skills;

use cooee_auth::secrets;
use cooee_base::{clock, disk, hex, links, note, random, redact, runner, toml_text, write_private};
use cooee_connectors::mcp;
use cooee_proto::{Body, Card, action, api, env_var, routines, shed_proto};
use cooee_store::{Thread, perf};

pub use provider::{Entry, Plain, Provider, Providers, Spec, agents_fix};
pub use shed::{Agent, Launch, SHED_MIN_PROTOCOL, Shed, ShedError, Streamed, shed_fix};
pub use shed_client::Calls;
