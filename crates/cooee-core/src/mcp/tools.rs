//! cooee's own MCP tools: each one's name, its schema, the agent route it calls and what it says when that route
//! answers with no text.

mod persona;
mod routine;

use serde_json::{Value, json};

/// One own tool: its name, its shape, its route and its fixed answer (empty: the route's text).
pub(crate) struct Own(
    pub &'static str,
    pub fn() -> Value,
    pub &'static str,
    pub &'static str,
);

pub(crate) const ALL: &[Own] = &[
    persona::ASK_PERSONA,
    routine::CREATE_ROUTINE,
    HISTORY,
    MAIL,
    persona::PROPOSE_SERVER,
    REACT,
    REMEMBER,
    persona::SECRET,
    persona::SKILL,
    routine::STOP_ROUTINE,
    persona::UPDATE_PERSONA,
];

fn history() -> Value {
    json!({
        "name": "history",
        "description": "Search your persona's past threads (query: words; at most 5 hits, each a thread ref, date and snippet), or read one (thread: its ref; paged with before); in a consolidation run, neither gives what is new since the last run.",
        "inputSchema": { "type": "object", "properties": {
            "log":{"type":"string","description":"read your work log for YYYY-MM-DD UTC"},
            "query": { "type": "string" },
            "thread": { "type": "string" },
            "before": { "type": "integer", "description": "the older: before= a read ended with" },
            "limit": { "type": "integer", "description": "fewer hits, at most 5" }
        } }
    })
}

const HISTORY: Own = Own("history", history, "/mcp/agent/history", "");

fn mail() -> Value {
    json!({
        "name": "mail",
        "description": "Your persona's own inbox: list (unread, newest first), search (by sender or date), read (one mail by id, marked read) or send (one recipient; the owner approves it unless a rule allows that recipient). At most 10 lines a list, 8,000 characters a read; a verification code in it is typed with secret MAIL_CODE, never shown.",
        "inputSchema": { "type": "object", "properties": {
            "list": { "type": "boolean" },
            "search": { "type": "object", "properties": { "from": { "type": "string" }, "date": { "type": "string", "description": "part of the date, like 2026-11-20" } } },
            "read": { "type": "string", "description": "a mail's id, as a list shows it" },
            "send": { "type": "object", "required": ["to", "subject", "text"], "properties": {
                "to": { "type": "string" }, "subject": { "type": "string" }, "text": { "type": "string" }
            } }
        } }
    })
}

const MAIL: Own = Own("mail", mail, "/mcp/agent/mail", "");

fn react() -> Value {
    json!({
        "name": "react",
        "description": "React to the owner's message with one emoji in this chat, the way a person would, before or instead of a reply. Without `message`, it reacts to their newest one.",
        "inputSchema": { "type": "object", "required": ["emoji"], "properties": {
            "emoji": { "type": "string", "description": "one emoji, like 👋" },
            "message": { "type": "integer", "description": "the owner's message's id" }
        } }
    })
}

const REACT: Own = Own("react", react, "/mcp/agent/react", "");

fn remember() -> Value {
    json!({
        "name": "remember",
        "description": "Add a note to your persona's memory (2,000 characters in all), replace one with text, or forget some by id. Your notes reach you as `- [id] text` in every new session.",
        "inputSchema": { "type": "object", "properties": {
            "scope": {"type":"string","enum":["owner","persona","log"],"description":"owner proposes a shared fact for approval"},
            "text": { "type": "string" },
            "replaces": { "type": "string", "description": "the id of the note text replaces" },
            "forget": { "type": "array", "items": { "type": "string" }, "description": "ids of notes to drop" }
        } }
    })
}

const REMEMBER: Own = Own("remember", remember, "/mcp/agent/remember", "");
