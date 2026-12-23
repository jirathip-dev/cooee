//! cooee's hub: the threads as they run on shed, with their turns, rooms, cards, approvals and routines' host, how
//! each launches ([`recipe`]), and Chief's tools; the HTTP over it is `cooee-http`'s.

#![forbid(unsafe_code)]

pub mod chief;
mod hub;
pub mod recipe;
#[cfg(test)]
#[path = "../../cooee-base/src/scratch.rs"]
mod scratch;
pub mod turns;

use cooee_push::{self as push, net};

pub use chief::Desk;
pub use hub::*;
pub use recipe::{Data, profiles, recipe, refused, seated};
