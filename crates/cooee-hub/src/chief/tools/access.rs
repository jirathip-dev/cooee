use cooee_core::chief::{Access, Carded};

use crate::chief::prelude::*;

#[derive(Deserialize)]
struct Ask {
    persona: String,
    #[serde(flatten)]
    rest: Value,
}

fn shape(_: &Hub) -> Value {
    json!({ "name": "access", "description": "Change a persona's variables or MCP servers (each given is replaced whole). The owner approves a card with agent.toml's diff with Face ID; nothing changes before. A refusal starts with IS_CHIEF, NO_PERSONA, NO_SERVER or BAD_ARGS.",
        "inputSchema": { "type": "object", "required": ["persona"], "properties": {
            "persona": { "type": "string" },
            "env": { "type": "object", "additionalProperties": { "type": "string" }, "description": "all its variables: plain text, or secret:<NAME>" },
            "mcp": { "type": "array", "items": { "type": "object", "required": ["server"], "properties": {
                "server": { "type": "string" }, "tools": { "type": "array", "items": { "type": "string" } } } },
                "description": "all its MCP servers" }
        } }
    })
}

fn run(d: &Desk, me: &Me, args: Value) -> Result<String, HubError> {
    let ask: Ask = parse(args)?;
    let (old, set) = (d.persona(&ask.persona)?, strict::<Access>(ask.rest)?);
    let carded = Carded::access(&d.dir, &old.id, set, &d.hub.mcp()?);
    d.hub.propose_change(me, carded)
}

pub(super) const TOOL: Tool = Tool("access", shape, run);
