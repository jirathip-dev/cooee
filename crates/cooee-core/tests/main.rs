//! Integration tests for `cooee-core`: TOML patching, Unix process groups, migration, and upgrade compatibility.
#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

mod disk;
#[cfg(unix)]
mod group;
mod migrate;
mod upgrade_compat;
