//! A persona on disk: its folder and files, its brief, what its sessions launch with, its fallback chain and routes.

mod brief;
mod check;
mod fallback;
mod home;
mod kept;
mod launch;
mod list;
pub mod main_chat;
pub mod route;
mod save;
mod upkeep;

pub use brief::*;
pub use check::*;
pub use cooee_proto::agents::*;
pub use fallback::*;
pub use home::*;
pub use launch::*;
pub use list::*;
pub use save::*;
pub use upkeep::*;

/// Chief's folder name and id.
pub const CHIEF: &str = "chief";
