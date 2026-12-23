//! The Live Activity and the widgets' glance (`cooee-proto`'s `activity`), and each device's activity tokens; the
//! APNs send is the server's.

#[cfg(test)]
mod tests;
mod tokens;

pub use cooee_proto::activity::*;
pub use tokens::{ActivityToken, Tokens, aps};
