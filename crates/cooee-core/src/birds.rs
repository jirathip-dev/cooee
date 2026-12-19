//! The birds' species and moods, shared by the renderer, the rows and the API.

use serde::{Deserialize, Serialize};

/// Species identifiers for Cooee's procedural 3D birds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BirdSpecies {
    Galah,
    Budgie,
    Cockatoo,
    Wren,
    Kookaburra,
    Magpie,
    Rosella,
    Lorikeet,
}

/// Live activity state rendered by a persona's 3D bird and row status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BirdMood {
    Idle,
    Thinking,
    Working,
    Speaking,
    NeedsYou,
    Sleeping,
}
