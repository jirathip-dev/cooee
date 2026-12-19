//! The CLI's own tests: flags, `setup`, `doctor`, `update`, `config init --git` and the shed client, no HTTP server.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers outside a #[test] fn: a failed step fails the test"
)]

#[path = "../support/mod.rs"]
mod support;

mod cli;
mod config_git;
mod existing;
mod setup;
mod shed;
mod shed_pool;
mod steps;
mod update;
mod update_chief;
mod update_faults;
