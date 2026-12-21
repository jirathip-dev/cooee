//! Core domain types and runtime for Cooee (Ardia architecture): threads and their SQLite store, personas, Chief,
//! memory, history search, rooms and the typed [`ChatCard`]s; no HTTP.

#![forbid(unsafe_code)]

pub mod action;
pub mod activity;
pub mod agents;
pub mod api;
pub mod ask;
mod birds;
mod bytes;
mod chat;
pub mod chief;
pub mod clock;
mod config;
pub mod connectors;
pub mod devices;
pub mod disk;
pub mod gitignore;
pub mod group;
pub mod history;
mod login;
pub mod logins;
pub mod logs;
pub mod mail;
pub mod mcp;
pub mod memory;
pub mod migrate;
pub mod models;
pub mod ops;
pub mod out;
pub mod pairing;
pub mod perf;
pub mod profiles;
pub mod provider;
mod providers;
mod root;
pub mod routines;
pub mod rules;
pub mod runner;
#[cfg(test)]
mod scratch;
pub mod secrets;
mod shed;
pub mod skills;
pub mod storage;
mod store;
pub mod voice;

pub use root::*;
