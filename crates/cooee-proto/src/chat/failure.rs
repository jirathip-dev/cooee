use super::{Body, Item, Turn};
use crate::shed_proto::ApprovalOption;

/// Why a chat's last turn gave no reply: the card that offers Retry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// What went wrong, a sentence.
    pub why: String,
    /// The open card that moves the chat to another account, when its persona has one.
    pub item: Option<u64>,
    /// That card's accounts, a button each.
    pub accounts: Vec<ApprovalOption>,
}

fn sentence(said: &str) -> Option<String> {
    let said = said.trim().trim_end_matches('.');
    let mut chars = said.chars();
    let first = chars.next()?.to_uppercase();
    Some(first.chain(chars).chain(['.']).collect())
}

fn unanswered(items: &[Item]) -> bool {
    let last = items.iter().rev().find_map(|i| match &i.body {
        Body::You { .. } => Some(true),
        Body::Agent { .. } | Body::File(_) => Some(false),
        Body::Card(r) => Some(r.sent.is_some()),
        _ => None,
    });
    last == Some(true)
}

impl Item {
    /// The open card that offers the chat's other accounts after a usage limit.
    #[must_use]
    pub fn moves_account(&self) -> bool {
        self.waits()
            && matches!(&self.body, Body::Approval { card, .. } if card.form.as_deref() == Some("fallback"))
    }
}

impl Failure {
    /// The failure `turn` left in a chat of `items`; none while it runs, once it replied, or when the agent stopped with nothing left to answer.
    #[must_use]
    pub fn of(turn: &Turn, items: &[Item]) -> Option<Self> {
        let note = turn.note.as_deref().unwrap_or_default();
        let why = match turn.state.as_str() {
            "error" => sentence(note).unwrap_or_else(|| "Something went wrong.".to_owned()),
            "unconnected" => sentence(note).unwrap_or_else(|| "It couldn’t start.".to_owned()),
            "limited" if note.is_empty() => "This account has reached its limit.".to_owned(),
            "limited" => format!("This account has reached its limit until {note}."),
            "ended" if unanswered(items) => "The agent stopped.".to_owned(),
            _ => return None,
        };
        let card = items.iter().rev().find(|i| i.moves_account());
        let accounts = card.map(|i| match &i.body {
            Body::Approval { options, .. } => {
                options.iter().filter(|o| o.id != "wait").cloned().collect()
            }
            _ => Vec::new(),
        });
        Some(Self {
            why,
            item: card.map(|i| i.id),
            accounts: accounts.unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn failed(state: &str, note: Option<&str>, items: &Value) -> Option<Failure> {
        let turn = Turn {
            state: state.to_owned(),
            note: note.map(str::to_owned),
            ..Turn::default()
        };
        let items: Vec<Item> = serde_json::from_value(items.clone()).unwrap();
        Failure::of(&turn, &items)
    }

    #[test]
    fn a_failed_turn_says_why_and_a_working_or_finished_one_says_nothing() {
        let asked =
            json!([{ "id": 1, "at": 1, "seq": 1, "kind": "you", "text": "hi", "random_id": "r" }]);
        let why = |state, note| failed(state, note, &asked).map(|f| f.why);
        assert_eq!(why("working", None), None);
        assert_eq!(why("done", None), None);
        assert_eq!(
            why("error", Some("the network dropped")).unwrap(),
            "The network dropped."
        );
        assert_eq!(why("error", None).unwrap(), "Something went wrong.");
        assert_eq!(why("ended", None).unwrap(), "The agent stopped.");
        let done = json!([asked[0], { "id": 2, "at": 2, "seq": 2, "kind": "agent", "text": "hello", "stop_reason": "end_turn" }]);
        assert_eq!(
            failed("ended", None, &done),
            None,
            "nothing is left to answer"
        );
    }

    #[test]
    fn a_limit_offers_the_open_card_s_other_accounts() {
        let card = |tapped: Value| {
            json!([{ "id": 7, "at": 1, "seq": 0, "kind": "approval", "tool": "claude capped", "form": "fallback",
                "tapped": tapped,
                "options": [{ "id": "codex · work", "name": "codex · work", "kind": "" },
                            { "id": "wait", "name": "wait", "kind": "" }] }])
        };
        let open = failed("limited", Some("15:00"), &card(Value::Null)).unwrap();
        assert_eq!(open.why, "This account has reached its limit until 15:00.");
        assert_eq!((open.item, open.accounts.len()), (Some(7), 1));
        let taken = failed("limited", None, &card(json!("wait"))).unwrap();
        assert_eq!((taken.item, taken.accounts.len()), (None, 0));
    }
}
