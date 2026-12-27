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
mod mention;
pub mod pairing;
mod plain;
pub mod provider;
mod push;
mod queue;
mod retired;
mod room;
pub mod routines;
pub mod rules;
pub mod secrets;
pub mod skills;
pub mod storage;
mod unknown;

pub use birds::{BirdMood, BirdSpecies, PersonaBird};
pub use chat::{
    Answer, Asked, Body, Card, CardKind, Chart, ChartKind, ChatCard, Choice, ChoiceOption, Clock,
    Detail, Ending, FILE_MAX, Failure, Field, FileKind, Folded, Form, Input, Item, Persona, Ran,
    Reach, Reacted, Screen, SentFile, Series, Summary, Table, Turn, Unknown, Via, sealed_page,
    text_page,
};
pub use devices::{Asking, Peek};
pub use env::env_var;
pub use mention::{mention_handle, mention_key, mentions};
pub use plain::plain;
pub use push::ApnsEnv;
pub use queue::Queued;
pub use retired::Retired;
pub use room::{Member, Reason, RoomTurn};
pub use shed_proto;
pub use unknown::unknown_keys;

/// Whether `n` is its type's zero, for `skip_serializing_if`.
pub fn is_zero<T: Default + PartialEq>(n: &T) -> bool {
    *n == T::default()
}
