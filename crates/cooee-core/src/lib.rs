//! cooee's runtime, whole: the settings file, Chief, a persona asking another, profiles, the log files and the
//! folder's migrations, and every runtime crate under it (`cooee-store`, `-auth`, `-connectors`, `-agents`,
//! `-routines`) re-exported with the wire types of `cooee-proto`; no HTTP.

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

pub use config::{Apns, Config, ConfigError, Fresh, Perf, save_roots};
pub use cooee_agents::{
    Agent, Calls, Entry, Launch, Plain, Provider, Providers, SHED_MIN_PROTOCOL, Shed, ShedError,
    Spec, Streamed, agents, agents_fix, logins, mail, memory, models, provider, rules, shed_fix,
    skills,
};
pub use cooee_auth::{Claim, Credential, Device, Devices, devices, label, pairing, secrets};
pub use cooee_base::{
    clock, disk, gitignore, group, links, note, out, random, redact, runner, say, say_open, sha256,
    write_private,
};
pub use cooee_connectors::connectors;
pub use cooee_proto::{
    Answer, ApnsEnv, Asked, Asking, BirdMood, BirdSpecies, Body, Card, CardKind, Chart, ChartKind,
    ChatCard, Choice, ChoiceOption, Field, Form, Input, Item, Member, Peek, Persona, PersonaBird,
    Queued, Reason, RoomTurn, Series, Summary, Table, Turn, Via, action, env_var, shed_proto,
    storage,
};
pub use cooee_routines::{api, history, ops, routines};
pub use cooee_store::{Change, Chat, Kind, Message, Role, Store, StoreError, Thread, perf};
pub use cooee_voice as voice;
pub use profiles::Profile;
