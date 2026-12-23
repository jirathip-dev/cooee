//! The MCP servers and their registry: `cooee-connectors`' `mcp`, and the registry as the config file keeps it.

mod registry;

pub use cooee_connectors::mcp::*;
pub use registry::{add, edit, load};
