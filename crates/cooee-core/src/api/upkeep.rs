//! Settings › Storage, the app's own timings and Chief's MCP calls: `/storage`, `/perf`, `/mcp/agent/chief*`.

use serde::{Deserialize, Serialize};

use crate::storage::{Retained, Storage};

/// `POST /storage/prune`'s answer: what the prune removed and the storage after.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pruned {
    /// What it archived, trimmed and deleted.
    pub pruned: Retained,
    /// The storage now.
    pub storage: Storage,
}

/// `POST /perf`: an app timing (`tap`, `event`, `echo`, or `first`/`fresh`/`kept` and a screen) in ms.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timing {
    /// Its name.
    pub name: String,
    /// How long it took.
    pub ms: u64,
}

/// `POST /mcp/agent/chief/tools` and `/mcp/agent/chief`: Chief's thread and its MCP call (`{tool, arguments}`),
/// which is MCP's own free-form JSON.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ChiefAsk {
    /// The calling thread.
    pub thread: String,
    /// The MCP call.
    #[serde(default)]
    pub server: serde_json::Value,
}
