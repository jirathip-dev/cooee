//! The Sign-ins wire types: each provider account with its state and usage, starting, following and ending a login.

use serde::{Deserialize, Serialize};

use crate::{provider::AccountSignIn, shed_proto::Account};

/// The share of a usage window at which Settings warns.
pub const WARN_PCT: u32 = 80;

/// One provider account, as `GET /signins` lists it: shed's account, its sign-in state and what Settings shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignIn {
    /// `<provider>/<name>`.
    pub id: String,
    /// `<provider> · <who>` (`main login` for the default account).
    pub title: String,
    /// Its sign-in state.
    pub state: AccountSignIn,
    /// When its limit resets (Unix seconds): its own limit, else its fullest window's.
    #[serde(default)]
    pub resets_at: Option<u64>,
    /// Its fullest usage window's id, when at or over [`WARN_PCT`].
    #[serde(default)]
    pub hot: Option<String>,
    /// shed's account, usage windows and all.
    pub account: Account,
}

/// `POST /logins/{provider}`: sign in to `account` (none: the default), or add a new one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LoginStart {
    /// The account (none or empty: the default).
    pub account: Option<String>,
    /// Add a new account instead.
    pub new: bool,
}

/// An account of a provider: `POST /logins/{provider}/signout`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountRef {
    /// The account's name.
    pub account: String,
}

/// `POST /logins/{provider}/send`: a code from the sign-in page, typed into the login.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginCode {
    /// The code.
    pub text: String,
}
