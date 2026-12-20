//! Integration tests for `cooee`: HTTP API, CLI setup/update, and tool commands.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers outside a #[test] fn: a failed step fails the test"
)]

mod support;

mod api;
#[path = "setup/mod.rs"]
mod setup_suite;
mod tools;

pub(crate) use api::{served, threads};
pub(crate) use setup_suite::setup;
