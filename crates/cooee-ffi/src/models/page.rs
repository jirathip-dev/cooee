use cooee_proto::RoomTurn;
use cooee_proto::api::Slice;

use super::{ChatItem, QueuedMessage, RoomAskEvent, TurnState};
use crate::FfiError;

/// A slice of a thread.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ThreadPage {
    /// Oldest first.
    pub items: Vec<ChatItem>,
    /// How many older items there are.
    pub skipped_before: u64,
    pub turn: TurnState,
    pub queue: Vec<QueuedMessage>,
    /// The first message while its thread connects, not yet an item.
    pub pending: Option<String>,
    /// The oldest ask that waits on the owner, when it isn't among `items`.
    #[uniffi(default = None)]
    pub waiting: Option<ChatItem>,
    /// Resume the thread's stream after this.
    pub cursor: String,
    /// A group's open asks, each under the bot that asks.
    pub asks: Vec<RoomAskEvent>,
    /// In a group, whose turn it is.
    pub taking: Option<RoomTurn>,
}

impl ThreadPage {
    pub(crate) fn new(slice: Slice) -> Result<Self, FfiError> {
        let waiting = slice.waiting.as_ref();
        let waiting = waiting.filter(|w| slice.items.iter().all(|i| i.id != w.id));
        Ok(Self {
            waiting: waiting.map(ChatItem::new).transpose()?,
            items: slice
                .items
                .iter()
                .map(ChatItem::new)
                .collect::<Result<_, _>>()?,
            skipped_before: u64::try_from(slice.skipped_before).unwrap_or(u64::MAX),
            turn: slice.turn.into(),
            queue: slice.queue.into_iter().map(Into::into).collect(),
            pending: slice.pending.map(|p| p.text),
            cursor: slice.cursor,
            asks: slice
                .asks
                .into_iter()
                .map(RoomAskEvent::new)
                .collect::<Result<_, _>>()?,
            taking: slice.taking,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ItemBody;

    fn page(items: &str, waiting: &str) -> ThreadPage {
        let slice = format!(
            r#"{{"items":[{items}],"skipped_before":9,"skipped_after":0,"turn":{{"text":"","state":"blocked"}},"cursor":"","queue":[],"waiting":{waiting}}}"#
        );
        ThreadPage::new(cooee_proto::api::codec::decode(slice.as_bytes()).unwrap()).unwrap()
    }

    #[test]
    fn an_ask_before_the_page_comes_once_also_when_it_is_newer() {
        let newer = r#"{"id":1,"at":1,"kind":"retina","waits":true}"#;
        let waiting = page("", newer).waiting.unwrap();
        let text = "Update Cooee to see this".to_owned();
        assert_eq!((waiting.id, waiting.body), (1, ItemBody::Note { text }));
        let known = r#"{"id":1,"at":1,"kind":"approval","tool":"config","form":"config","options":[],"detail":"+a"}"#;
        let waiting = page("", known).waiting.unwrap();
        assert!(matches!(waiting.body, ItemBody::Card { folded: None, .. }));
        for item in [newer, known] {
            let shown = page(item, item);
            assert_eq!((shown.items.len(), shown.waiting), (1, None));
        }
        assert_eq!(page("", "null").waiting, None);
    }
}
