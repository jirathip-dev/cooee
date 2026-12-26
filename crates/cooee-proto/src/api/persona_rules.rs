use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::rules::{Asks, Rule};

/// One rule, and how Settings reads it out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleRow {
    /// The rule.
    #[serde(flatten)]
    pub rule: Rule,
    /// It in plain words.
    pub words: String,
}

impl From<Rule> for RuleRow {
    fn from(rule: Rule) -> Self {
        Self {
            words: rule.words(),
            rule,
        }
    }
}

/// `POST /personas/{id}/rules`: a rule in the owner's words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewRule {
    /// `allow`, `ask` or `deny`.
    pub effect: String,
    /// The kind of action.
    pub kind: String,
    /// What it matches.
    pub pattern: String,
    /// The folder it applies in (none: any).
    #[serde(default)]
    pub folder: Option<PathBuf>,
}

/// `GET` / `PUT /personas/{id}/asks`: when the persona asks first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsksMode {
    /// The mode.
    pub asks: Asks,
}
