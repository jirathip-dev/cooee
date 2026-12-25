use serde::{Deserialize, Serialize};

use super::{Asked, ChatCard};
use crate::agents::show::Sent;

/// How an answered card ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    Done,
    Denied,
    Failed,
}

/// The one line an answered card folds to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folded {
    /// The line (`You picked 2 seats`, `Edit a.rs · allowed`).
    pub text: String,
    /// How it ended.
    pub ending: Ending,
}

fn picked(card: &ChatCard, sent: &Sent) -> String {
    match card {
        ChatCard::Choice(c) if c.options.iter().any(|o| o.label == sent.line) => {
            format!("You picked {}", sent.line)
        }
        ChatCard::Form(f) if f.title.is_empty() => "You filled in the form".to_owned(),
        ChatCard::Form(f) => format!("{} · sent", f.title),
        _ => format!("You wrote “{}”", sent.line),
    }
}

fn settled(ask: &Asked) -> Folded {
    let line = ask.status.as_deref().unwrap_or_default();
    let said = line.trim_start_matches(['✓', '✗', ' ']);
    let option = ask.picked.as_deref().unwrap_or_default();
    let named = ask.options.iter().find(|o| o.id == option);
    let said = match named {
        Some(o) if said.is_empty() || said.starts_with(option) => o.name.as_str(),
        _ => said,
    };
    let refused = named.is_some_and(|o| o.kind.starts_with("reject") || o.id == "reject");
    let ending = if ask.failed {
        Ending::Failed
    } else if line.starts_with('✗') || refused || option == "deny" {
        Ending::Denied
    } else {
        Ending::Done
    };
    let parts = [ask.title.as_str(), said];
    let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    Folded {
        text: parts.join(" · "),
        ending,
    }
}

impl ChatCard {
    /// The line it folds to once answered (`sent`, for a persona's own card); none while it waits, or when it asks nothing.
    #[must_use]
    pub fn folded(&self, sent: Option<&Sent>) -> Option<Folded> {
        if let Some(ask) = self.ask() {
            return (!ask.waits).then(|| settled(ask));
        }
        sent.map(|s| Folded {
            text: picked(self, s),
            ending: Ending::Done,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::Item;

    fn asked(answer: &Value) -> Option<Folded> {
        let mut item = json!({ "id": 3, "at": 0, "seq": 3, "kind": "approval", "tool": "Use your Mini?",
            "options": [{ "id": "allow", "name": "Allow once", "kind": "allow_once" },
                        { "id": "no", "name": "Deny", "kind": "reject_once" }] });
        let (into, from) = (item.as_object_mut().unwrap(), answer.as_object().unwrap());
        into.extend(from.clone());
        let item: Item = serde_json::from_value(item).unwrap();
        ChatCard::asked(&item).unwrap().folded(None)
    }

    #[test]
    fn an_answered_ask_folds_to_its_title_and_the_button_s_words() {
        assert_eq!(asked(&json!({})), None, "it still waits");
        let yes = asked(&json!({ "tapped": "allow", "by": "iPhone" })).unwrap();
        assert_eq!(yes.text, "Use your Mini? · Allow once");
        assert_eq!(yes.ending, Ending::Done);
        let no = asked(&json!({ "chosen": "no" })).unwrap();
        assert_eq!(
            (no.text.as_str(), no.ending),
            ("Use your Mini? · Deny", Ending::Denied)
        );
        let gone = asked(&json!({ "line": "stale: the agent moved on" })).unwrap();
        assert_eq!(gone.text, "Use your Mini? · stale: the agent moved on");
    }

    #[test]
    fn an_answered_choice_says_what_the_owner_picked_or_wrote() {
        let card: ChatCard =
            serde_json::from_value(json!({ "kind": "choice", "question": "Seats?",
            "options": [{ "value": "2", "label": "2 seats" }], "other": "Something else" }))
            .unwrap();
        let sent = |answer: Value, line: &str| {
            let sent = json!({ "answer": answer, "line": line, "by": "Mac", "at": 1 });
            card.folded(Some(&serde_json::from_value(sent).unwrap()))
                .unwrap()
                .text
        };
        let picked = json!({ "kind": "choice", "choice": "2" });
        assert_eq!(sent(picked, "2 seats"), "You picked 2 seats");
        let wrote = json!({ "kind": "other", "text": "three" });
        assert_eq!(sent(wrote, "three"), "You wrote “three”");
        assert_eq!(card.folded(None), None);
    }
}
