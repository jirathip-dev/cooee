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
