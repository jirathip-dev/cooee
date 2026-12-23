//! A saved secret as Settings lists it (#1043).

use serde::{Deserialize, Serialize};

/// A saved secret as the Secrets sheet lists it: its name, whose it is, who used it and when; never its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    /// The name it is saved under (`FLIGHTS_KEY`, `coder.SITE_KEY`, `connector.linear.main`).
    pub key: String,
    /// Its variable's or account's name.
    pub name: String,
    /// The persona it was saved for.
    pub persona: Option<String>,
    /// The connector whose sign-in it is.
    pub connector: Option<String>,
    /// The personas that used it.
    pub used_by: Vec<String>,
    /// When it was last used, in unix seconds.
    pub last_used: Option<u64>,
}
