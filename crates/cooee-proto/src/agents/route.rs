//! What an agent is for, how Chief may reach it (#802) and who may ask it (#1000).

use serde::{Deserialize, Serialize};

/// What an agent is for, as Chief's routing tool lists it: a few words and one "use me for …" line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Purpose {
    /// A few words, at most 40 characters.
    pub role: String,
    /// One line, at most 120 characters: what to use it for.
    #[serde(rename = "use")]
    pub use_for: String,
}

/// How Chief may reach an agent: delegate (Chief asks and sums up) or hand-off (its own chat opens for the owner).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
#[expect(missing_docs, reason = "the enum's line names each variant in order")]
pub enum Mode {
    Delegate,
    HandOff,
}

/// Who may ask an agent with `ask_persona`: any persona, only Chief, or none (#1000).
#[expect(missing_docs, reason = "the enum's line names each variant in order")]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WhoCanMessage {
    #[default]
    Anyone,
    Chief,
    #[serde(rename = "none")]
    Nobody,
}

impl WhoCanMessage {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if passes a reference"
    )]
    pub(super) const fn is_anyone(&self) -> bool {
        matches!(self, Self::Anyone)
    }
}
