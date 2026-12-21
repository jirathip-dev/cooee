//! The typed `/api/v1` API end to end: `cooee serve` on the fake shed, each area's calls exchanging core's structs.

mod alerts;
mod connectors;
mod devices;
mod events;
mod mcp;
mod meta;
mod ops_instances;
mod pairing;
mod persona_rules;
mod personas;
mod places;
mod routines;
mod send;
mod settings;
mod status;
mod terminals;
pub(crate) mod threads;
mod turns;

use crate::support::{Cooee, FakeShed, scratch, version};

/// `cooee serve` in a fresh scratch folder `name` on a fresh fake shed, paired; keep the shed alive with it.
#[must_use]
pub fn served(name: &str, extra: &str) -> (Cooee, FakeShed) {
    let dir = scratch(name);
    let shed = FakeShed::start(&dir.join("shed"), version());
    (Cooee::start(&dir, &shed.dir, extra), shed)
}
