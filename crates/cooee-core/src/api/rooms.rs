//! A room's own payloads (#154, #178): a member's open ask and why the turns stopped.

use serde::{Deserialize, Serialize};

use crate::Item;

/// A member's ask as its room shows it (#178): the member, its session (where the answer goes) and the card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomAsk {
    /// The member's persona id.
    pub member: String,
    /// The member's session's thread id.
    pub session: String,
    /// The approval, as the member's session has it.
    pub item: Item,
}

/// A `room-stop` event's payload: why the turns on the owner's message stopped.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomStop {
    /// `done` (every turn taken), `cap` (six turns on one message), `stop` (the owner stopped it) or `deadline`
    /// (ten minutes passed).
    pub reason: String,
}

/// `POST /rooms`: a new room's title, its members (persona ids) and its key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewRoom {
    /// Its title (empty: the members' names).
    #[serde(default)]
    pub title: String,
    /// The members' persona ids.
    pub members: Vec<String>,
    /// Its key: creating again with it adopts the first.
    pub random_id: String,
}

/// `POST /threads/{id}/members`: seats `persona` (at `at`), or removes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seat {
    /// The persona id.
    pub persona: String,
    /// Remove it instead.
    #[serde(default)]
    pub remove: bool,
    /// Where it sits (none: last).
    #[serde(default)]
    pub at: Option<usize>,
}
