//! A persona's `[mail]` settings (#220); #3 ports the inbox runtime (IMAP/SMTP, hooks).

use serde::{Deserialize, Serialize};

/// A persona's `[mail]`: off unless `on`; each credential a secret's name, never its value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Inbox {
    /// Switched on.
    pub on: bool,
    /// Its address, `<persona>@<owner's domain>`.
    pub address: String,
    /// The secret a catch-all router signs its POSTs to `/hooks/mail/<persona>` with; empty: read over `imap`.
    pub hook: String,
    /// The IMAP mailbox URL, like `imaps://mail.example.com/INBOX`.
    pub imap: String,
    /// The SMTP URL it sends through, like `smtps://mail.example.com:465`.
    pub smtp: String,
    /// The IMAP and SMTP user.
    pub user: String,
    /// The secret holding that user's password.
    pub password: String,
}
