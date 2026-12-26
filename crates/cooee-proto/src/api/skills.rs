use serde::{Deserialize, Serialize};

/// A skill: its name and one line on when to use it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillRow {
    /// Its name.
    pub name: String,
    /// When to use it.
    pub description: String,
}

/// A "teach" action a chat offers its persona (`skill`: save as a skill, `routine`: make it a routine).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Teach {
    /// Its label.
    pub label: String,
    /// Its action, as `POST /personas/{id}/teach` takes it.
    pub action: String,
}

/// `POST /personas/{id}/teach`: thread `thread` is asked to do `action`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeachAsk {
    /// The teach action (`skill` or `routine`).
    pub action: String,
    /// The persona's chat it is asked in.
    pub thread: String,
}

/// A skill by name: `POST /personas/{id}/library` adds it from the library.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillName {
    /// Its name.
    pub name: String,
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
