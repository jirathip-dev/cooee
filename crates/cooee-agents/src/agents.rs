mod brief;
mod check;
mod fallback;
mod home;
mod kept;
mod launch;
mod list;
pub mod main_chat;
mod remove;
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
pub use remove::*;
pub use save::*;
pub use upkeep::*;

/// Chief's folder name and id.
pub const CHIEF: &str = "chief";
