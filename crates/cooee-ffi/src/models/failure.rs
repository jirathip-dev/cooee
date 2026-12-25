use cooee_proto::api::codec;
use cooee_proto::{Failure, Item, Turn};

use super::{AskOption, ChatItem, TurnState};

/// Why the last message got no reply, and the bot's other accounts it could use: `item` is the card that moves it to one.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatFailure {
    pub why: String,
    pub item: Option<u64>,
    pub accounts: Vec<AskOption>,
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "UniFFI hands an exported function owned values"
)]
#[uniffi::export]
#[must_use]
/// The failure `turn` left over `items`; none while it works, or once it replied.
pub fn chat_failure(turn: TurnState, items: Vec<ChatItem>) -> Option<ChatFailure> {
    let items = items.iter().map(|i| codec::decode(i.encoded.as_bytes()));
    let items: Vec<Item> = items.filter_map(Result::ok).collect();
    let turn = Turn {
        state: turn.state,
        note: turn.note,
        ..Turn::default()
    };
    Failure::of(&turn, &items).map(|f| ChatFailure {
        why: f.why,
        item: f.item,
        accounts: f.accounts.iter().map(AskOption::new).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_offers_the_other_accounts_from_its_card() {
        let card = r#"{"id":7,"at":1,"seq":0,"kind":"approval","tool":"claude capped","form":"fallback",
            "options":[{"id":"codex · work","name":"codex · work","kind":""},{"id":"wait","name":"wait","kind":""}]}"#;
        let item = ChatItem::new(&codec::decode(card.as_bytes()).unwrap()).unwrap();
        let turn = TurnState {
            state: "limited".into(),
            note: Some("15:00".into()),
            ..TurnState::default()
        };
        let failure = chat_failure(turn.clone(), vec![item]).unwrap();
        assert_eq!(failure.item, Some(7));
        assert_eq!(failure.accounts[0].label, "codex · work");
        let state = "done".into();
        assert_eq!(chat_failure(TurnState { state, ..turn }, vec![]), None);
    }
}
