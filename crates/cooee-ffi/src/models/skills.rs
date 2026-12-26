use cooee_proto::api::{FetchedSkill, SkillDraft, SkillRow, Teach};
use cooee_proto::skills;

/// One skill row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SkillItem {
    pub name: String,
    pub description: String,
}

impl From<SkillRow> for SkillItem {
    fn from(s: SkillRow) -> Self {
        Self {
            name: s.name,
            description: s.description,
        }
    }
}

/// A whole skill, or a draft of one: its name, when the bot uses it, and what it says.
#[uniffi::remote(Record)]
pub struct SkillDraft {
    pub name: String,
    pub description: String,
    pub body: String,
}

/// A skill read from a link and not saved yet.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LinkedSkill {
    pub link: String,
    pub skill: SkillDraft,
    /// The commit it was read at: saving it takes the same text.
    pub commit: String,
    /// Its file's web page.
    pub source: String,
}

impl LinkedSkill {
    #[must_use]
    pub(crate) fn new(link: String, f: FetchedSkill) -> Self {
        Self {
            link,
            skill: f.skill,
            commit: f.commit,
            source: f.source,
        }
    }
}

/// A skill's name as the owner reads it: `trip-notes` is `Trip notes`.
#[uniffi::export]
#[must_use]
pub fn skill_title(name: &str) -> String {
    skills::title(name)
}

/// What to save for the skill `old`, with its name as the owner typed it.
#[uniffi::export]
#[must_use]
pub fn skill_draft(old: &str, typed: &str, description: &str, body: &str) -> SkillDraft {
    skills::draft(old, typed, description, body)
}

/// One teach action offered in the persona panel.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TeachAction {
    pub label: String,
    pub action: String,
}

impl From<Teach> for TeachAction {
    fn from(t: Teach) -> Self {
        Self {
            label: t.label,
            action: t.action,
        }
    }
}
