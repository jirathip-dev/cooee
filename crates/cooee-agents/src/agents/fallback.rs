pub mod chain;

pub use cooee_proto::agents::{Capped, Seat};

/// The account that asks shed to pick the one with the most headroom and switch on a limit (#765).
pub const AUTO: &str = "auto";

/// The account that is the provider's own login.
pub(crate) const DEFAULT: &str = "default";
