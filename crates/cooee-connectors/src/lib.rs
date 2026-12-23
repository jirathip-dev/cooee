//! cooee's connectors and MCP: the reviewed catalogue and its sign-ins, the server registry's entries, cooee's own
//! MCP server and the per-thread proxy.

#![forbid(unsafe_code)]

pub mod connectors;
pub mod mcp;
#[cfg(test)]
#[path = "../../cooee-base/src/scratch.rs"]
mod scratch;

use cooee_auth::secrets;
#[cfg(test)]
use cooee_base::lock_of;
use cooee_base::{clock, lock_file, random, redact, runner, sha256, write_private};
use cooee_proto::{Body, Card, agents, api, env_var, routines, shed_proto};
