use std::collections::HashMap;

use cooee_proto::shed_proto::ApprovalOption;
use cooee_proto::{Answer, ChartKind, ChatCard, Detail, Input};
use serde_json::Value;

/// A card in the chat.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum CardView {
    Prose {
        markdown: String,
    },
    Choice {
        question: String,
        options: Vec<CardOption>,
        recommended: Option<String>,
        other: Option<String>,
    },
    Table {
        title: String,
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Chart {
        title: String,
        kind: ChartKind,
        x: Vec<String>,
        series: Vec<ChartSeries>,
    },
    Form {
        title: String,
        fields: Vec<FormField>,
        submit: String,
    },
    Ask {
        ask: AskCard,
    },
}

/// One option of a persona's choice.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CardOption {
    pub value: String,
    pub label: String,
}

/// One series of a chart.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChartSeries {
    pub name: String,
    pub values: Vec<f64>,
}

/// One field of a form: `options` is a picker's, `toggle` an on/off, otherwise text with its placeholder.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FormField {
    pub name: String,
    pub label: String,
    pub toggle: bool,
    pub options: Vec<String>,
    pub placeholder: String,
}

/// A button on an [`AskCard`]; `face_id` when answering with it takes Face ID.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AskOption {
    pub id: String,
    pub label: String,
    /// `allow_once`, `allow_always`, `reject_once`, `reject_always`, or empty.
    pub kind: String,
    pub face_id: bool,
}

/// A card waiting on the owner: its title, the lines under it and its buttons.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AskCard {
    pub title: String,
    pub details: Vec<Detail>,
    pub options: Vec<AskOption>,
    /// It takes a typed value that only the app sees.
    pub secret: bool,
}

/// The owner's answer to a bot's own card; a form's is what was typed or picked by field name, and each switch.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum CardAnswer {
    Choice {
        value: String,
    },
    Other {
        text: String,
    },
    Form {
        typed: HashMap<String, String>,
        on: HashMap<String, bool>,
    },
}

impl From<CardAnswer> for Answer {
    fn from(answer: CardAnswer) -> Self {
        match answer {
            CardAnswer::Choice { value } => Self::Choice { choice: value },
            CardAnswer::Other { text } => Self::Other { text },
            CardAnswer::Form { typed, on } => {
                let typed = typed
                    .into_iter()
                    .map(|(name, text)| (name, text.trim().to_owned()))
                    .filter(|(_, text)| !text.is_empty())
                    .map(|(name, text)| (name, Value::String(text)));
                let on = on.into_iter().map(|(name, on)| (name, Value::Bool(on)));
                Self::Form {
                    values: typed.chain(on).collect(),
                }
            }
        }
    }
}

impl CardView {
    pub(crate) fn new(card: &ChatCard) -> Self {
        match card {
            ChatCard::Prose { markdown } => Self::Prose {
                markdown: markdown.clone(),
            },
            ChatCard::Choice(c) => Self::Choice {
                question: c.question.clone(),
                options: c
                    .options
                    .iter()
                    .map(|o| CardOption {
                        value: o.value.clone(),
                        label: o.label.clone(),
                    })
                    .collect(),
                recommended: c.recommended.clone(),
                other: c.other.clone(),
            },
            ChatCard::Table(t) => Self::Table {
                title: t.title.clone(),
                columns: t.columns.clone(),
                rows: t.rows.clone(),
            },
            ChatCard::Chart(c) => Self::Chart {
                title: c.title.clone(),
                kind: c.chart,
                x: c.x.clone(),
                series: c
                    .series
                    .iter()
                    .map(|s| ChartSeries {
                        name: s.name.clone(),
                        values: s.values.clone(),
                    })
                    .collect(),
            },
            ChatCard::Form(f) => Self::Form {
                title: f.title.clone(),
                fields: f.fields.iter().map(field).collect(),
                submit: f.submit.clone(),
            },
            _ => Self::Ask {
                ask: AskCard::new(card),
            },
        }
    }
}

fn field(f: &cooee_proto::Field) -> FormField {
    let (toggle, options, placeholder) = match &f.input {
        Input::Text { placeholder } => (false, vec![], placeholder.clone()),
        Input::Toggle => (true, vec![], String::new()),
        Input::Picker { options } => (false, options.clone(), String::new()),
    };
    FormField {
        name: f.name.clone(),
        label: f.label.clone(),
        toggle,
        options,
        placeholder,
    }
}

impl AskCard {
    fn new(card: &ChatCard) -> Self {
        let ask = card.ask();
        let options = ask.map_or_default(|ask| {
            let option = |o: &ApprovalOption| AskOption {
                face_id: ask.face_id.contains(&o.id),
                ..AskOption::new(o)
            };
            ask.options.iter().map(option).collect()
        });
        Self {
            title: ask.map_or_default(|a| a.title.clone()),
            details: card.details(),
            options,
            secret: matches!(card, ChatCard::Secret { .. }),
        }
    }
}

impl AskOption {
    pub(crate) fn new(o: &ApprovalOption) -> Self {
        Self {
            id: o.id.clone(),
            label: o.name.clone(),
            kind: o.kind.clone(),
            face_id: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_answer_leaves_out_what_was_left_blank() {
        let sent = CardAnswer::Form {
            typed: [("when", " 9am "), ("note", " ")]
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .into(),
            on: [("bag".to_owned(), false)].into(),
        };
        let Answer::Form { values } = sent.into() else {
            panic!("not a form's answer")
        };
        let want = serde_json::json!({ "when": "9am", "bag": false });
        assert_eq!(Value::Object(values), want);
    }
}
