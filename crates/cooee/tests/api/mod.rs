mod alerts;
mod answers;
mod connectors;
mod devices;
mod events;
mod mcp;
mod memory;
mod meta;
mod notifications;
mod ops_instances;
mod pairing;
mod persona_rules;
mod personas;
mod personas_gone;
mod places;
mod routines;
mod send;
mod settings;
mod signins;
mod skills;
mod status;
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
