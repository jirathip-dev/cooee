#![forbid(unsafe_code)]

pub mod activity;
pub mod ask;
pub mod chief;
mod config;
pub mod logs;
pub mod mcp;
pub mod migrate;
pub mod profiles;
#[cfg(test)]
#[path = "../../cooee-base/src/scratch.rs"]
mod scratch;
#[cfg(test)]
mod tests;

use cooee_base::{note_retired, toml_text};
use cooee_proto::Retired;

pub use config::{Apns, Config, ConfigError, Fresh, Perf, change_roots};
pub use cooee_agents::{
    Agent, Calls, Entry, Launch, Plain, Provider, Providers, SHED_MIN_PROTOCOL, Shed, ShedError,
    Spec, Streamed, agents, agents_fix, logins, mail, memory, models, provider, rules, shed_fix,
    skills,
};
pub use cooee_auth::{Claim, Credential, Device, Devices, devices, label, pairing, secrets};
pub use cooee_base::{
    clock, create_private, disk, gitignore, group, locked, note, out, random, redact, runner, say,
    say_open, sha256, write_private,
};
pub use cooee_computer as computer;
pub use cooee_connectors::connectors;
pub use cooee_proto::{
    Answer, ApnsEnv, Asked, Asking, BirdMood, BirdSpecies, Body, Card, CardKind, Chart, ChartKind,
    ChatCard, Choice, ChoiceOption, FILE_MAX, Failure, Field, Form, Input, Item, Member, Peek,
    Persona, PersonaBird, Queued, Reason, RoomTurn, Screen, SentFile, Series, Summary, Table, Turn,
    Unknown, Via, action, env_var, mention_key, mentions, plain, shed_proto, storage, unknown_keys,
};
pub use cooee_routines::{api, history, ops, routines};
pub use cooee_store::{
    Change, Chat, First, Given, Kind, Message, Role, Store, StoreError, Thread, Unanswered, perf,
};
pub use cooee_voice as voice;
pub use profiles::Profile;
