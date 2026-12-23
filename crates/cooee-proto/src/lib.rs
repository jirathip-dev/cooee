//! cooee's wire types: what the server, the app (`cooee-ffi`), the desktop and the birds all read and write, and the
//! pure words and checks on them. No disk, network, crypto or SQLite lives here, so every client builds beside the
//! runtime (`cooee-core`) instead of behind it.

#![forbid(unsafe_code)]

pub mod action;
pub mod activity;
pub mod agents;
pub mod api;
mod birds;
mod chat;
mod devices;
mod env;
pub mod logins;
pub mod mail;
pub mod mcp;
pub mod memory;
pub mod pairing;
pub mod provider;
mod push;
mod queue;
mod retired;
mod room;
pub mod routines;
pub mod rules;
pub mod secrets;
pub mod storage;

pub use birds::{BirdMood, BirdSpecies, PersonaBird};
pub use chat::{
    Answer, Asked, Body, Card, CardKind, Chart, ChartKind, ChatCard, Choice, ChoiceOption, Field,
    Form, Input, Item, Persona, Ran, Reach, Reacted, Series, Summary, Table, Turn, Via,
};
pub use devices::{Asking, Peek};
pub use env::env_var;
pub use push::ApnsEnv;
pub use queue::Queued;
pub use retired::Retired;
pub use room::{Member, Reason, RoomTurn};
pub use shed_proto;

/// Whether `n` is its type's zero, for `skip_serializing_if`.
pub fn is_zero<T: Default + PartialEq>(n: &T) -> bool {
    *n == T::default()
}
