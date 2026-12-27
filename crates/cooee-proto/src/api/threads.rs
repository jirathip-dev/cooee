use serde::{Deserialize, Serialize};

use super::RoomAsk;
use crate::{Item, Queued, RoomTurn, Turn};

/// A slice of a thread's items, with the turn in progress and the page event it is current to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slice {
    /// The items, oldest first.
    pub items: Vec<Item>,
    /// How many older items there are.
    pub skipped_before: usize,
    /// How many newer items there are.
    pub skipped_after: usize,
    /// The turn in progress.
    pub turn: Turn,
    /// Resume the event stream after this (`<boot>.<rev>`).
    pub cursor: String,
    /// The first message while its thread connects, not yet an item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<Pending>,
    /// The messages queued for the turns after this one.
    pub queue: Vec<Queued>,
    /// The oldest config card that waits (#553 row 32), else the oldest ask this version can't read, wherever it is.
    pub waiting: Option<Item>,
    /// A room's members' open asks (#178).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asks: Vec<RoomAsk>,
    /// In a room, whose turn it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taking: Option<RoomTurn>,
}

/// A thread's first message while it connects: its text and the start's id (the item it becomes has it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    /// The message.
    pub text: String,
    /// The start's `random_id`.
    pub random_id: String,
}

/// A new thread's or room's id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Created {
    /// Its id.
    pub id: String,
}
