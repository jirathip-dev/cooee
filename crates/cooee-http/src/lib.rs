//! cooee's typed `/api/v1` over the hub: the routes, the gate in front of them, the wire's shared pieces, and the
//! crash log `/status` reports.

#![forbid(unsafe_code)]

pub mod crash;
mod gate;
pub mod hooks;
mod http;
mod router;
mod routes;
mod routing;
#[cfg(test)]
#[path = "../../cooee-base/src/scratch.rs"]
mod scratch;

use cooee_core::api::Health;
use cooee_hub::{Hub, HubError, Out, Resume, chief, now, recipe, turns};
use cooee_push::{Category, Level, Note};

pub use gate::API;
pub use router::{Served, router};

/// The server's health: what `/api/v1/health` answers.
#[must_use]
pub fn health() -> Health {
    Health {
        ok: true,
        version: env!("CARGO_PKG_VERSION").to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_reports_ok() {
        assert!(health().ok);
    }
}
