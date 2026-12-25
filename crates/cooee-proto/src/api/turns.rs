use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{Answer, pairing::Assertion};

/// A start's or a message's `random_id`: never empty (the server keys a start or a send once on it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Tag(pub String);

impl TryFrom<String> for Tag {
    type Error = &'static str;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        if s.is_empty() {
            Err("random_id is empty")
        } else {
            Ok(Self(s))
        }
    }
}

impl From<Tag> for String {
    fn from(t: Tag) -> Self {
        t.0
    }
}

/// A file sent with a message: its name and its bytes, base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    /// Its name.
    pub name: String,
    /// Its bytes, base64 (standard alphabet, padded).
    pub data: String,
}

impl File {
    /// Encodes `data` as standard padded base64 for upload with `name`.
    #[must_use]
    pub fn from_bytes(name: String, data: &[u8]) -> Self {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        Self {
            name,
            data: STANDARD.encode(data),
        }
    }
}

/// A new thread: its agent (or persona `profile`), folder, first message and how it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
    /// The agent: shed's record name.
    pub agent: String,
    /// The working folder (empty: the persona's or the default; `scratch`: a fresh scratch folder).
    #[serde(default)]
    pub folder: PathBuf,
    /// The first message.
    pub text: String,
    /// The start's key: a start again with it adopts the first.
    pub random_id: Tag,
    /// The provider account (none: the default).
    #[serde(default)]
    pub account: Option<String>,
    /// Start it in the background: answer at once, connect after.
    #[serde(default)]
    pub background: bool,
    /// The persona (none or empty: a plain thread).
    #[serde(default)]
    pub profile: Option<String>,
    /// The model (empty: the persona's or the agent's default).
    #[serde(default)]
    pub model: String,
    /// The effort (empty: the persona's or the agent's default).
    #[serde(default)]
    pub effort: String,
    /// A setup chat (#270): the persona's own, told how to edit itself.
    #[serde(default)]
    pub setup: bool,
    /// Files sent with the first message.
    #[serde(default)]
    pub files: Vec<File>,
}

/// The owner's answer to an approval card: its item, the option picked, a value (a secret, a thread) and, when the option needs Face ID, the passkey's assertion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Approve {
    /// The approval's item id.
    pub item: u64,
    /// The option's id.
    pub option: String,
    /// What it sends with it (a secret card's value, a thread card's thread).
    #[serde(default)]
    pub value: Option<String>,
    /// The Face ID assertion an option that needs proof carries.
    #[serde(default)]
    pub passkey: Option<Assertion>,
}

/// The owner's answer to a persona's own card: `POST /threads/{id}/act`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Act {
    /// The card's item id.
    pub item: u64,
    /// The option, free text or form values.
    pub answer: Answer,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::codec::decode;

    #[test]
    fn a_start_reads_with_its_defaults_and_refuses_an_empty_random_id() {
        let start: Start = decode(br#"{"agent":"claude","text":"hi","random_id":"r1"}"#).unwrap();
        assert_eq!(
            (start.random_id.0.as_str(), start.folder, start.background),
            ("r1", PathBuf::new(), false)
        );
        assert!(decode::<Start>(br#"{"agent":"claude","text":"hi","random_id":""}"#).is_err());
        let a: Approve = decode(br#"{"item":3,"option":"allow"}"#).unwrap();
        assert_eq!((a.item, a.value, a.passkey), (3, None, None));
    }
}
