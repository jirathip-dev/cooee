//! The CLI's own tests: flags, `setup`, `doctor`, `update`, `config init --git` and the shed client, no HTTP server.

mod cli;
mod config_git;
mod existing;
pub(crate) mod setup;
mod shed;
mod shed_pool;
mod steps;
mod update;
mod update_chief;
mod update_faults;
