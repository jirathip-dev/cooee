//! Typed Rules and Shed Terminal models for Swift.

use cooee_proto::action::Kind;
use cooee_proto::api::{RuleRow, TerminalLine, TerminalScreen, TerminalShell, TerminalUpdate};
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

/// One running shed terminal (`GET /terminals`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TerminalShellInfo {
    pub name: String,
    pub owner: bool,
    pub cmd: String,
    pub state: Option<String>,
}

impl From<TerminalShell> for TerminalShellInfo {
    fn from(t: TerminalShell) -> Self {
        Self {
            name: t.name,
            owner: t.owner,
            cmd: t.cmd,
            state: t.state,
        }
    }
}

/// One changed row of a terminal screen update.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TerminalLineInfo {
    pub row: u16,
    pub text: String,
}

impl From<TerminalLine> for TerminalLineInfo {
    fn from(l: TerminalLine) -> Self {
        Self {
            row: l.row,
            text: l.text,
        }
    }
}

/// One screen update streamed from `GET /terminals/{name}/watch`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TerminalUpdateInfo {
    pub full: bool,
    pub rows: u16,
    pub cols: u16,
    pub cursor_row: u16,
    pub cursor_col: u16,
    pub lines: Vec<TerminalLineInfo>,
}

impl From<TerminalUpdate> for TerminalUpdateInfo {
    fn from(u: TerminalUpdate) -> Self {
        Self {
            full: u.full,
            rows: u.rows,
            cols: u.cols,
            cursor_row: u.cursor_row,
            cursor_col: u.cursor_col,
            lines: u.lines.into_iter().map(Into::into).collect(),
        }
    }
}

/// A plain screen snapshot (`GET /terminals/{name}/screen`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TerminalScreenInfo {
    pub lines: Vec<String>,
}

impl From<TerminalScreen> for TerminalScreenInfo {
    fn from(s: TerminalScreen) -> Self {
        Self { lines: s.lines }
    }
}
