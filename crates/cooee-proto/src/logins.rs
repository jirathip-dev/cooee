//! A provider's login as Settings › Sign-ins follows it.

use serde::{Deserialize, Serialize};

use crate::shed_proto::Account;

/// A provider's login as the page sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// `running`, `ended` (`why` says how) or `none`.
    pub state: String,
    /// The terminal's screen, as shed redacts it, while it runs.
    pub screen: String,
    /// The links on the screen.
    pub links: Vec<String>,
    /// How the last login ended.
    pub why: Option<String>,
    /// The account it was for, as `account.status` read it once the login ended.
    pub account: Option<Account>,
}
