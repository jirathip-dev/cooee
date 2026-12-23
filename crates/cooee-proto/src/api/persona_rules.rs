//! A persona's Rules and Skills wire types: each rule in plain words, the approval mode, and skill drafts and links.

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

/// A skill: its name, its one-line description and its body. A draft to save, or a saved one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillDraft {
    /// Its name (`meal-plan`).
    pub name: String,
    /// When to use it, one line.
    pub description: String,
    /// What it says.
    pub body: String,
}

/// A skill as the list gives it: its name and description, never its body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillEntry {
    /// Its name.
    pub name: String,
    /// When to use it.
    pub description: String,
}

/// `POST /personas/{id}/skill-link`: a skill's link, and the commit to pin (pinned: it is saved).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillLink {
    /// The link.
    pub link: String,
    /// The commit to save it at.
    #[serde(default)]
    pub commit: Option<String>,
}

/// A skill fetched from a link at one commit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FetchedSkill {
    /// The skill.
    #[serde(flatten)]
    pub skill: SkillDraft,
    /// The repo's git url.
    pub url: String,
    /// The commit it was read at.
    pub commit: String,
    /// The `SKILL.md`'s path in the repo.
    pub path: String,
    /// The file's web page at that commit.
    pub source: String,
}
