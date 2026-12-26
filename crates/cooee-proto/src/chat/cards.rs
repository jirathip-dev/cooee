mod asked;
mod detail;
mod folded;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use asked::Asked;
pub(crate) use asked::short;
pub use detail::Detail;
pub use folded::*;

/// One card in a chat; `kind` names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatCard {
    Prose {
        markdown: String,
    },
    Choice(Choice),
    Table(Table),
    Chart(Chart),
    Form(Form),
    Approval {
        #[serde(flatten)]
        ask: Asked,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<crate::action::Kind>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        persona: Option<Persona>,
        subject: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paths: Vec<String>,
        #[serde(default)]
        outside: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    Run {
        #[serde(flatten)]
        ask: Asked,
        command: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paths: Vec<String>,
    },
    Secret {
        #[serde(flatten)]
        ask: Asked,
        name: String,
    },
    Config {
        #[serde(flatten)]
        ask: Asked,
        diff: String,
    },
    Proposal {
        #[serde(flatten)]
        ask: Asked,
        detail: String,
    },
    Thread {
        #[serde(flatten)]
        ask: Asked,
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
    Text {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        placeholder: String,
    },
    Toggle,
    Picker {
        options: Vec<String>,
    },
}

/// The owner's answer to a persona's card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Answer {
    Choice { choice: String },
    Other { text: String },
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
