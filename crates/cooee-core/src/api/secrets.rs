//! The Secrets wire types: the saved names (never values), and the Face ID-guarded view, save and remove.

use serde::{Deserialize, Serialize};

use crate::{pairing::Assertion, secrets::Listed};

/// `GET /secrets`: every saved secret's name and who uses it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretList {
    /// The secrets.
    pub secrets: Vec<Listed>,
}

/// `POST /secrets/{view,set,remove}`: the key, the value to save, and the passkey assertion each needs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretCall {
    /// `FLIGHTS_KEY`, `persona.FLIGHTS_KEY` or `connector.<id>.<account>`.
    pub key: String,
    /// The value to save (`set` only): one line.
    #[serde(default)]
    pub value: Option<String>,
    /// The Face ID assertion.
    #[serde(default)]
    pub passkey: Option<Assertion>,
}

/// `POST /secrets/view`'s answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretValue {
    /// The value.
    pub value: String,
}
