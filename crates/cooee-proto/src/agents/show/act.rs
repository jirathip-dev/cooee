use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::read::fits;
use crate::{Answer, ChatCard, Choice, Form, Input};

const MAX: usize = 8_000;

/// The one answer a card took.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    /// The answer.
    pub answer: Answer,
    /// What the chat shows under the card: the option's label, the owner's text, or the form's submit label.
    pub line: String,
    /// The device that sent it.
    pub by: String,
    /// When, in Unix milliseconds.
    pub at: u64,
}

/// A persona's reply as a card, as a chat item holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    /// The card.
    pub card: ChatCard,
    /// The owner's one answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<Sent>,
}

/// An accepted answer as the persona's next turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    /// The reply it answers.
    pub item: u64,
    /// What the persona gets.
    pub text: String,
    /// The queue's id for it: one per reply.
    pub random_id: String,
}

/// Why an answer is not delivered; `Value` names the value.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(missing_docs, reason = "each variant names a refusal")]
pub enum Unsent {
    Gone,
    Answered,
    NotListed,
    Value(String),
}

impl fmt::Display for Unsent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone => f.write_str("that reply is gone"),
            Self::Answered => f.write_str("that reply has its answer already"),
            Self::NotListed => f.write_str("the persona's card doesn't take that"),
            Self::Value(k) => write!(f, "`{k}` isn't a value that card takes"),
        }
    }
}

fn choice(c: &Choice, a: &Answer) -> Result<String, Unsent> {
    match a {
        Answer::Choice { choice } => c
            .options
            .iter()
            .find(|o| &o.value == choice)
            .map(|o| o.label.clone())
            .ok_or_else(|| Unsent::Value("choice".into())),
        Answer::Other { text } if c.other.is_some() && fits(text) => Ok(text.clone()),
        Answer::Other { .. } => Err(Unsent::Value("other".into())),
        Answer::Form { .. } => Err(Unsent::NotListed),
    }
}

fn form(f: &Form, a: &Answer) -> Result<String, Unsent> {
    let Answer::Form { values } = a else {
        return Err(Unsent::NotListed);
    };
    for (k, v) in values {
        let fits = f
            .fields
            .iter()
            .find(|x| &x.name == k)
            .is_some_and(|x| match &x.input {
                Input::Text { .. } => v.as_str().is_some_and(fits),
                Input::Toggle => v.is_boolean(),
                Input::Picker { options } => {
                    v.as_str().is_some_and(|s| options.iter().any(|o| o == s))
                }
            });
        if !fits {
            return Err(Unsent::Value(k.clone()));
        }
    }
    Ok(f.submit.clone())
}

/// What the persona reads for the answer `a`.
#[must_use]
pub fn said(a: &Answer) -> String {
    let json = serde_json::to_value(a).unwrap_or_else(|_| Value::Null);
    format!("[The owner answered your card]: {json}")
}

/// The answer `a` to reply `item` (`card`, answered `sent`), checked; `None` when it took this same answer already.
pub fn told(
    (item, card, sent): (u64, &ChatCard, Option<&Sent>),
    a: &Answer,
    (by, at): (&str, u64),
) -> Result<Option<(Sent, Told)>, Unsent> {
    if let Some(s) = sent {
        return if s.answer == *a {
            Ok(None)
        } else {
            Err(Unsent::Answered)
        };
    }
    let line = match card {
        ChatCard::Choice(c) => choice(c, a)?,
        ChatCard::Form(f) => form(f, a)?,
        _ => return Err(Unsent::NotListed),
    };
    let text = said(a);
    if text.len() > MAX {
        return Err(Unsent::Value("values".into()));
    }
    let told = Told {
        item,
        text,
        random_id: format!("act-{item}"),
    };
    let sent = Sent {
        answer: a.clone(),
        line,
        by: by.to_owned(),
        at,
    };
    Ok(Some((sent, told)))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::agents::show::{kit, read};

    const FORM: &str = r#"{"kind": "form", "submit": "Book", "fields": [
        {"name": "when", "label": "When", "input": {"type": "text"}},
        {"name": "seat", "label": "Seat", "input": {"type": "picker", "options": ["aisle", "window"]}}]}"#;

    fn answer(v: serde_json::Value) -> Answer {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn a_form_answer_is_checked_field_by_field_and_taken_once() {
        let card = read(kit("ask").unwrap(), FORM).unwrap();
        let good = answer(json!({"kind": "form", "values": {"when": "9am", "seat": "aisle"}}));
        let (sent, next) = told((4, &card, None), &good, ("iPhone", 9))
            .unwrap()
            .unwrap();
        assert_eq!((sent.line.as_str(), sent.by.as_str()), ("Book", "iPhone"));
        assert_eq!(next.random_id, "act-4");
        assert!(next.text.starts_with("[The owner answered your card]: {"));
        assert_eq!(
            told((4, &card, Some(&sent)), &good, ("iPhone", 10)),
            Ok(None)
        );
        let other = answer(json!({"kind": "form", "values": {"seat": "aisle"}}));
        assert_eq!(
            told((4, &card, Some(&sent)), &other, ("iPhone", 10)),
            Err(Unsent::Answered)
        );
        let bad = answer(json!({"kind": "form", "values": {"seat": "floor"}}));
        assert_eq!(
            told((4, &card, None), &bad, ("iPhone", 9)),
            Err(Unsent::Value("seat".into()))
        );
        let unknown = answer(json!({"kind": "form", "values": {"wipe": true}}));
        assert_eq!(
            told((4, &card, None), &unknown, ("iPhone", 9)),
            Err(Unsent::Value("wipe".into()))
        );
    }

    #[test]
    fn a_choice_takes_one_of_its_options_or_its_free_text() {
        let text = r#"{"kind": "choice", "question": "Plan?", "other": "Revise…",
            "options": [{"value": "ok", "label": "Approve"}, {"value": "no", "label": "Reject"}]}"#;
        let card = read(kit("show").unwrap(), text).unwrap();
        let pick = answer(json!({"kind": "choice", "choice": "ok"}));
        let (sent, _) = told((2, &card, None), &pick, ("Mac", 1)).unwrap().unwrap();
        assert_eq!(sent.line, "Approve");
        let revise = answer(json!({"kind": "other", "text": "Shorter"}));
        let (sent, _) = told((2, &card, None), &revise, ("Mac", 1))
            .unwrap()
            .unwrap();
        assert_eq!(sent.line, "Shorter");
        let missing = answer(json!({"kind": "choice", "choice": "maybe"}));
        assert!(told((2, &card, None), &missing, ("Mac", 1)).is_err());
        let prose = ChatCard::Prose {
            markdown: "hi".to_owned(),
        };
        assert_eq!(
            told((2, &prose, None), &pick, ("Mac", 1)),
            Err(Unsent::NotListed)
        );
    }
}
