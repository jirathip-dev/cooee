use serde_json::{Value, json};

use super::Own;

fn ask_persona() -> Value {
    json!({
        "name": "ask_persona",
        "description": "Ask another persona (unless its Who can message me setting keeps you out) and wait for its reply. The owner sees the exchange as a linked thread. A refusal starts with NOT_ALLOWED, DEPTH, TIMEOUT or OFFLINE.",
        "inputSchema": { "type": "object", "required": ["persona", "message"], "properties": {
            "persona": { "type": "string", "description": "its id" },
            "message": { "type": "string" },
            "timeout": { "type": "integer", "description": "seconds to wait, at most 600 (default 300)" }
        } }
    })
}

pub(super) const ASK_PERSONA: Own = Own("ask_persona", ask_persona, "/mcp/agent/ask", "");

fn propose_server() -> Value {
    let schema = json!({
        "type": "object",
        "required": ["name", "type", "why"],
        "properties": {
            "name": { "type": "string", "description": "lowercase letters, digits, - and _" },
            "type": { "type": "string", "enum": ["stdio", "http", "sse"] },
            "command": { "type": "string", "description": "a stdio server's program" },
            "args": { "type": "array", "items": { "type": "string" } },
            "url": { "type": "string", "description": "an http or sse server's URL" },
            "why": { "type": "string", "description": "what the owner gets from it" }
        }
    });
    json!({
        "name": "propose_server",
        "description": "Propose an MCP server for cooee's registry. The owner sees the exact command or URL and approves it with Face ID; it is added switched off, and nothing runs before that.",
        "inputSchema": schema
    })
}

pub(super) const PROPOSE_SERVER: Own = Own(
    "propose_server",
    propose_server,
    "/mcp/agent/propose",
    "Proposed. The owner sees a card with the exact command or URL; once approved with Face ID it is added switched off. Nothing has run.",
);

fn secret() -> Value {
    json!({
        "name": "secret",
        "description": "Have a secret (a password, an API key) typed into a terminal you run, without ever seeing it: one your persona saved is typed at once; else the owner drops it with Face ID, typed once (save: kept in the keychain for your persona and its environment, to reuse). You only get `secret NAME entered`.",
        "inputSchema": { "type": "object", "required": ["name", "terminal"], "properties": {
            "name": { "type": "string", "description": "a variable's name, like CRUNCHBASE_KEY" },
            "terminal": { "type": "string", "description": "the shed terminal it is typed into, then enter" },
            "why": { "type": "string", "description": "what it is for, for the owner" },
            "save": { "type": "boolean", "description": "keep it for your persona to reuse (default: once, never stored)" }
        } }
    })
}

pub(super) const SECRET: Own = Own("secret", secret, "/mcp/agent/secret", "");

fn skill() -> Value {
    json!({
        "name": "skill",
        "description": "Read one of your skills (read: its name), or propose a new one or an edit (propose); the owner approves a proposal before it is saved.",
        "inputSchema": { "type": "object", "properties": {
            "read": { "type": "string" },
            "propose": { "type": "object", "required": ["name", "description", "body"], "properties": {
                "name": { "type": "string", "description": "lowercase letters, digits and -" },
                "description": { "type": "string", "description": "one line, at most 120 characters" },
                "body": { "type": "string" },
                "replaces": { "type": "string", "description": "the skill it edits" }
            } }
        } }
    })
}

pub(super) const SKILL: Own = Own("skill", skill, "/mcp/agent/skill", "");

fn update_persona() -> Value {
    json!({
        "name": "update_persona",
        "description": "Rewrite your persona's Character or Instructions (the whole text of each given). In a setup chat it is saved at once; elsewhere the owner approves a card with the diff first. It reaches your next session.",
        "inputSchema": { "type": "object", "properties": {
            "character": { "type": "string", "description": "who you are, your tone" },
            "instructions": { "type": "string", "description": "your standing rules" }
        } }
    })
}

pub(super) const UPDATE_PERSONA: Own =
    Own("update_persona", update_persona, "/mcp/agent/persona", "");
