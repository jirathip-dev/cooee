//! An agent (a persona) as `agent.toml` and `/personas` hold it, and what its replies' cards may be.

mod agent;
pub mod route;
mod runs;
mod seat;
pub mod show;

pub use agent::*;
pub use runs::*;
pub use seat::*;
