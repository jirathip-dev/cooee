use cooee_proto::action::Kind;
use cooee_proto::api::RuleRow;
use cooee_proto::rules::{Asks, Effect};

/// A rule's effect: allow, ask first, or deny.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleEffectKind {
    Allow,
    Ask,
    Deny,
}

impl From<Effect> for RuleEffectKind {
    fn from(e: Effect) -> Self {
        match e {
            Effect::Allow => Self::Allow,
            Effect::Ask => Self::Ask,
            Effect::Deny => Self::Deny,
        }
    }
}

impl RuleEffectKind {
    #[must_use]
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }
}

/// One approval rule as `GET /personas/{id}/rules` lists it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleItem {
    pub id: String,
    pub effect: RuleEffectKind,
    pub kind: Kind,
    pub pattern: String,
    pub folder: Option<String>,
    pub by: String,
    pub at: u64,
    pub words: String,
}

impl From<RuleRow> for RuleItem {
    fn from(r: RuleRow) -> Self {
        Self {
            id: r.rule.id,
            effect: r.rule.effect.into(),
            kind: r.rule.kind,
            pattern: r.rule.pattern,
            folder: r.rule.folder.map(|p| p.display().to_string()),
            by: r.rule.by,
            at: r.rule.at,
            words: r.words,
        }
    }
}

/// Input to `POST /personas/{id}/rules`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NewRuleInput {
    pub effect: RuleEffectKind,
    pub kind: Kind,
    pub pattern: String,
    pub folder: Option<String>,
}

/// A persona's fallback permission mode (`GET`/`PUT /personas/{id}/asks`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AsksModeKind {
    All,
    Risky,
    Skip,
}

impl From<Asks> for AsksModeKind {
    fn from(a: Asks) -> Self {
        match a {
            Asks::All => Self::All,
            Asks::Risky => Self::Risky,
            Asks::Skip => Self::Skip,
        }
    }
}

impl From<AsksModeKind> for Asks {
    fn from(a: AsksModeKind) -> Self {
        match a {
            AsksModeKind::All => Self::All,
            AsksModeKind::Risky => Self::Risky,
            AsksModeKind::Skip => Self::Skip,
        }
    }
}
