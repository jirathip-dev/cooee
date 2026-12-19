//! Core domain types and runtime for Cooee (Ardia architecture): threads and their SQLite store, personas, Chief,
//! memory, history search, rooms and the typed [`ChatCard`]s; no HTTP.

#![forbid(unsafe_code)]

pub mod action;
pub mod agents;
mod birds;
mod bytes;
mod chat;
pub mod chief;
pub mod clock;
mod config;
pub mod disk;
pub mod gitignore;
pub mod group;
pub mod history;
mod login;
pub mod logs;
pub mod mail;
pub mod mcp;
pub mod memory;
pub mod out;
pub mod perf;
mod root;
pub mod routines;
pub mod rules;
pub mod runner;
#[cfg(test)]
mod scratch;
pub mod skills;
pub mod storage;
mod store;

pub use root::*;
