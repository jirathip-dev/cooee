use serde::{Deserialize, Serialize};

/// A bot’s screen on its own computer: `live` while it uses it, `asks` once it asked the owner to, `yours` while the owner has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Screen {
    Live,
    Asks,
    Yours,
}
