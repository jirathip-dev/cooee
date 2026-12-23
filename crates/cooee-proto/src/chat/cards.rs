//! The typed cards a chat draws (replacing legacy `blocks`): what a persona sends with its `show` tool (prose, a
//! choice, a table, a chart, a form) and the cards the harness raises for the owner (an approval, a run card, a
//! secret, a config change, a thread pick), each projected from its [`Body::Approval`](super::Body::Approval) item.

mod asked;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use asked::Asked;

/// One card in a chat; `kind` names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatCard {
    /// Markdown: what a refused card falls back to.
    Prose { markdown: String },
    /// A choice of 2 to 4 options the owner taps, the recommended one first.
    Choice(Choice),
    /// A comparison.
    Table(Table),
    /// A bar, line or pie chart.
    Chart(Chart),
    /// Fields and a submit button (the `ask` kit only).
    Form(Form),
    /// An agent's approval: its options; for a persona's own action, what it does, where, and what it touches.
    Approval {
        #[serde(flatten)]
        ask: Asked,
        /// The kind of action.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<crate::action::Kind>,
        /// A persona harness request's words; none: the agent's own approval.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        persona: Option<Persona>,
        /// What it acts on: the path, command, URL or `server/tool`.
        subject: String,
        /// Where it runs: the persona's space, `~` for home.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
        /// The agent's own reason.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<String>,
        /// The paths it names.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paths: Vec<String>,
        /// It names a path outside its space.
        #[serde(default)]
        outside: bool,
        /// A change's detail, when it carries one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// A run card: what for, the command, its folder and what it touches; Approve / Deny with Face ID.
    Run {
        #[serde(flatten)]
        ask: Asked,
        /// The command.
        command: String,
        /// The folder it runs in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
        /// What it is for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<String>,
        /// The paths it touches.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paths: Vec<String>,
    },
    /// A masked secret the owner types, behind Face ID; it goes to its tool only, never to the agent.
    Secret {
        #[serde(flatten)]
        ask: Asked,
        /// The secret's name.
        name: String,
    },
    /// A config change: its diff, to apply or discard.
    Config {
        #[serde(flatten)]
        ask: Asked,
        /// The exact change.
        diff: String,
    },
    /// cooee's own proposal (an MCP server, a routine): its detail, Approve with Face ID.
    Proposal {
        #[serde(flatten)]
        ask: Asked,
        /// What it adds.
        detail: String,
    },
    /// A pick of a thread.
    Thread {
        #[serde(flatten)]
        ask: Asked,
        /// What it picks for.
        detail: String,
    },
}

/// A [`ChatCard`]'s kind, for the kits and the checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "each names the ChatCard variant of its name")]
pub enum CardKind {
    Prose,
    Choice,
    Table,
    Chart,
    Form,
    Approval,
    Run,
    Secret,
    Config,
    Proposal,
    Thread,
}

impl ChatCard {
    /// Its kind.
    #[must_use]
    pub const fn kind(&self) -> CardKind {
        match self {
            Self::Prose { .. } => CardKind::Prose,
            Self::Choice(_) => CardKind::Choice,
            Self::Table(_) => CardKind::Table,
            Self::Chart(_) => CardKind::Chart,
            Self::Form(_) => CardKind::Form,
            Self::Approval { .. } => CardKind::Approval,
            Self::Run { .. } => CardKind::Run,
            Self::Secret { .. } => CardKind::Secret,
            Self::Config { .. } => CardKind::Config,
            Self::Proposal { .. } => CardKind::Proposal,
            Self::Thread { .. } => CardKind::Thread,
        }
    }

    /// The owner's card fields, when it is one: none for a persona's own card.
    #[must_use]
    pub const fn ask(&self) -> Option<&Asked> {
        match self {
            Self::Approval { ask, .. }
            | Self::Run { ask, .. }
            | Self::Secret { ask, .. }
            | Self::Config { ask, .. }
            | Self::Proposal { ask, .. }
            | Self::Thread { ask, .. } => Some(ask),
            _ => None,
        }
    }

    /// Whether answering it takes Face ID: one of its options does.
    #[must_use]
    pub fn face_id(&self) -> bool {
        self.ask().is_some_and(|a| !a.face_id.is_empty())
    }
}

/// A persona harness request's words, as its card says them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Persona {
    /// `Wants to change a.md in its space: its reason.`
    pub sentence: String,
    /// `reads 2 files`, `uses create_issue from github`; none for another kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touches: Option<String>,
    /// A command's exit code, once it ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<i32>,
}

/// A [`ChatCard::Choice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// What it asks.
    pub question: String,
    /// 2 to 4 options.
    pub options: Vec<ChoiceOption>,
    /// The recommended option's value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended: Option<String>,
    /// The label of a free-text answer, when it takes one (`Revise…`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
}

/// One option of a [`Choice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChoiceOption {
    /// What the persona gets back.
    pub value: String,
    /// What the button says.
    pub label: String,
}

/// A [`ChatCard::Table`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// Its title.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// The column heads.
    pub columns: Vec<String>,
    /// The rows, a cell per column.
    pub rows: Vec<Vec<String>>,
}

/// How a [`Chart`] draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[expect(missing_docs, reason = "each names its chart")]
pub enum ChartKind {
    Bar,
    Line,
    Pie,
}

/// A [`ChatCard::Chart`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chart {
    /// Its title.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// How it draws.
    pub chart: ChartKind,
    /// The x labels.
    pub x: Vec<String>,
    /// The series, a value per x label.
    pub series: Vec<Series>,
}

/// One series of a [`Chart`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Series {
    /// Its name.
    pub name: String,
    /// Its values.
    pub values: Vec<f64>,
}

/// A [`ChatCard::Form`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Form {
    /// Its title.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Its fields.
    pub fields: Vec<Field>,
    /// The submit button's label.
    pub submit: String,
}

/// One field of a [`Form`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    /// The value's name.
    pub name: String,
    /// What the field says.
    pub label: String,
    /// How it is answered.
    pub input: Input,
}

/// How a [`Field`] is answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Input {
    /// Text, at most 2000 characters.
    Text {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        placeholder: String,
    },
    /// On or off.
    Toggle,
    /// One of `options`.
    Picker { options: Vec<String> },
}

/// The owner's answer to a persona's card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Answer {
    /// An option of a choice, by value.
    Choice { choice: String },
    /// A choice's free-text answer.
    Other { text: String },
    /// A form's values, by field name.
    Form { values: Map<String, Value> },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_card_round_trips_tagged_by_kind() {
        let card = ChatCard::Choice(Choice {
            question: "Allow access to sec.gov?".to_owned(),
            options: vec![
                ChoiceOption {
                    value: "once".to_owned(),
                    label: "Allow once".to_owned(),
                },
                ChoiceOption {
                    value: "deny".to_owned(),
                    label: "Deny".to_owned(),
                },
            ],
            recommended: Some("once".to_owned()),
            other: None,
        });
        let json = serde_json::to_value(&card).unwrap();
        assert_eq!(json["kind"], "choice");
        assert_eq!(json["options"][0]["label"], "Allow once");
        assert_eq!(serde_json::from_value::<ChatCard>(json).unwrap(), card);
        assert!(!card.face_id());
    }

    #[test]
    fn a_form_s_inputs_are_tagged_by_type() {
        let json = r#"{"kind": "form", "submit": "Book", "fields": [
            {"name": "when", "label": "When", "input": {"type": "text"}},
            {"name": "seat", "label": "Seat", "input": {"type": "picker", "options": ["aisle", "window"]}},
            {"name": "bag", "label": "Bag", "input": {"type": "toggle"}}]}"#;
        let ChatCard::Form(f) = serde_json::from_str(json).unwrap() else {
            panic!("not a form")
        };
        assert_eq!(f.fields.len(), 3);
        assert_eq!(
            f.fields[1].input,
            Input::Picker {
                options: vec!["aisle".to_owned(), "window".to_owned()]
            }
        );
        assert!(serde_json::from_str::<ChatCard>(r#"{"kind": "button"}"#).is_err());
    }
}
