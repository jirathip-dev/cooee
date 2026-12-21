//! Typed HTTP/SSE/APNs server for Cooee (zero server-driven `blocks`).

pub mod chief;
pub mod crash;
mod gate;
mod hooks;
mod http;
mod hub;
pub mod net;
mod push;
mod recipe;
mod routes;
#[cfg(test)]
mod scratch;
mod serve;
mod stop;
pub mod turns;

/// cooee's MCP processes (`cooee mcp serve`, `cooee mcp proxy`): core's, here where the CLI called them.
pub mod mcp {
    pub use cooee_core::mcp::{proxy, serve};
}

pub use chief::Desk;
use cooee_core::api::Health;
pub use gate::API;
pub use hub::*;
pub use net::Curl;
pub use push::{
    ActivityToken, Category, Event, Glanced, Level, Note, Overview, Pending, Push, Shown, Sub, due,
    kind, note, overview, rank,
};
pub use recipe::{Data, profiles, recipe, refused, seated};
pub use serve::{Served, serve};
pub use stop::{Stop, serve_until};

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
