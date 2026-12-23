use serde::{Deserialize, Serialize};

/// A provider as cooee's policy (`[[providers]]`, a module's defaults); its program's facts are shed's record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    /// Its name on the sheet: shed's provider of its accounts (`account.ls`).
    pub name: String,
    /// The ACP agent id it signs in, for the new-thread picker.
    pub agent: String,
    /// The dotted `_meta` key its ACP adapter takes an enforced settings object at; none: no profile `settings`.
    #[serde(default)]
    pub settings: String,
    /// The model a background run (#219) picks when it names none: its cheapest.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cheapest: String,
    /// The registered provider whose behaviour it gets (default: the one named `name`, else none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}
