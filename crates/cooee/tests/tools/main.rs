//! The CLI's tool commands without the HTTP server: `mcp ls|add|rm|enable|disable` and `agent add`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers outside a #[test] fn: a failed step fails the test"
)]

#[path = "../support/mod.rs"]
mod support;

mod mcp_registry;
mod samples;
