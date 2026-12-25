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
    /// Resume the thread's stream after this.
    pub cursor: String,
    /// A group's open asks, each under the bot that asks.
    pub asks: Vec<RoomAskEvent>,
    /// In a group, whose turn it is.
    pub taking: Option<RoomTurn>,
}

impl ThreadPage {
    pub(crate) fn new(slice: Slice) -> Result<Self, FfiError> {
        Ok(Self {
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
