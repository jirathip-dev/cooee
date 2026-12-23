//! cooee's server: it opens the hub and serves the typed HTTP, SSE and hooks until it is told to stop. The hub is
//! `cooee-hub`, the routes `cooee-http`, push `cooee-push`; what the CLI and an embedder call is re-exported here.

mod serve;
mod stop;

/// cooee's MCP processes (`cooee mcp serve`, `cooee mcp proxy`): core's, here where the CLI called them.
pub mod mcp {
    pub use cooee_core::mcp::{proxy, serve};
}

pub use cooee_http::{API, Served, crash, health};
pub use cooee_hub::*;
pub use cooee_push::{
    ActivityToken, Category, Event, Glanced, Level, Note, Overview, Pending, Push, Shown, Sub, due,
    kind, net, note, overview, rank,
};
pub use net::Curl;
pub use serve::serve;
pub use stop::{Stop, serve_until};
