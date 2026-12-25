mod agent;
mod computer;
mod config;
mod devices;
mod doctor;
mod export;
mod install;
mod mcp;
mod pair;
mod perf;
mod secrets;
mod send;
mod serve;
mod setup;
mod skill;
mod update;

use crate::cli::Command;

pub(crate) const ALL: &[Command] = &[
    Command {
        name: "agent",
        usage: agent::USAGE,
        flags: agent::FLAGS,
        run: agent::run,
    },
    Command {
        name: "computer",
        usage: computer::USAGE,
        flags: computer::FLAGS,
        run: computer::run,
    },
    Command {
        name: "config",
        usage: config::USAGE,
        flags: config::FLAGS,
        run: config::run,
    },
    Command {
        name: "devices",
        usage: devices::USAGE,
        flags: devices::FLAGS,
        run: devices::run,
    },
    Command {
        name: "doctor",
        usage: doctor::USAGE,
        flags: doctor::FLAGS,
        run: doctor::run,
    },
    Command {
        name: "export",
        usage: export::USAGE,
        flags: export::FLAGS,
        run: export::run,
    },
    Command {
        name: "install",
        usage: install::USAGE,
        flags: install::FLAGS,
        run: install::run,
    },
    Command {
        name: "mcp",
        usage: mcp::USAGE,
        flags: mcp::FLAGS,
        run: mcp::run,
    },
    Command {
        name: "pair",
        usage: pair::USAGE,
        flags: pair::FLAGS,
        run: pair::run,
    },
    Command {
        name: "perf",
        usage: perf::USAGE,
        flags: perf::FLAGS,
        run: perf::run,
    },
    Command {
        name: "secrets",
        usage: secrets::USAGE,
        flags: secrets::FLAGS,
        run: secrets::run,
    },
    Command {
        name: "send",
        usage: send::USAGE,
        flags: send::FLAGS,
        run: send::run,
    },
    Command {
        name: "serve",
        usage: serve::USAGE,
        flags: serve::FLAGS,
        run: serve::run,
    },
    Command {
        name: "setup",
        usage: setup::USAGE,
        flags: setup::FLAGS,
        run: setup::run,
    },
    Command {
        name: "skill",
        usage: skill::USAGE,
        flags: skill::FLAGS,
        run: skill::run,
    },
    Command {
        name: "update",
        usage: update::USAGE,
        flags: update::FLAGS,
        run: update::run,
    },
];
