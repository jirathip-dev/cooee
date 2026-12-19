//! The typed `/api/v1` API end to end: `cooee serve` on the fake shed, each area's calls exchanging core's structs.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers outside a #[test] fn: a failed step fails the test"
)]

#[path = "../support/mod.rs"]
mod support;

mod connectors;
mod devices;
mod events;
mod mcp;
mod meta;
mod pairing;
mod persona_rules;
mod personas;
mod places;
mod routines;
mod send;
mod settings;
mod status;
mod threads;
mod turns;

use support::{Cooee, FakeShed, scratch, version};

/// `cooee serve` in a fresh scratch folder `name` on a fresh fake shed, paired; keep the shed alive with it.
#[must_use]
pub fn served(name: &str, extra: &str) -> (Cooee, FakeShed) {
    let dir = scratch(name);
    let shed = FakeShed::start(&dir.join("shed"), version());
    (Cooee::start(&dir, &shed.dir, extra), shed)
}
