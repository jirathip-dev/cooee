use serde::{Deserialize, Serialize};

pub mod chain;

/// The account that asks shed to pick the one with the most headroom and switch on a limit (#765).
pub const AUTO: &str = "auto";

/// The account that is the provider's own login.
pub(crate) const DEFAULT: &str = "default";

/// One agent and account of a fallback chain (#76).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Seat {
    /// The ACP agent (`shed agents` id).
    pub agent: String,
    /// Its provider's account (none: the provider's default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

/// An agent and account a thread saw hit its usage limit (#76).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capped {
    /// The ACP agent.
    pub agent: String,
    /// Its account (empty: the system default).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub account: String,
    /// When it resets, as the harness said it (empty: not said).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub resets: String,
}
