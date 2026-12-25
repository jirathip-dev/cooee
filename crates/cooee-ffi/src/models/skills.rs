use cooee_proto::api::{SkillRow, Teach};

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
