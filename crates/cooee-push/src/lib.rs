//! Push (#4): each paired device's APNs tokens, the ES256 provider JWT, the one-at-a-time send queue, the alert of
//! a thread's change, and the Live Activity's APNs sends (its ranking and tokens are `cooee_core::activity`'s).

#![forbid(unsafe_code)]

mod activity;
mod apns;
mod crypto;
mod key;
pub mod net;
mod note;
#[cfg(test)]
#[path = "../../cooee-base/src/scratch.rs"]
mod scratch;
mod send;
mod subs;
mod worker;

pub use activity::*;
use crypto::apns_jwt;
pub use note::*;
pub use subs::*;
