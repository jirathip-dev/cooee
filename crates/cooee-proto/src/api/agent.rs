use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An agent's `secret` (#163): secret `name` typed into shed terminal `terminal`, why, and whether to keep it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretAsk {
    /// Its name, a variable's (`CRUNCHBASE_KEY`).
    pub name: String,
    /// Why it is wanted.
    #[serde(default)]
    pub why: String,
    /// The terminal it is typed into.
    pub terminal: String,
    /// Kept in the keychain for the thread's persona, to be typed again without asking.
    #[serde(default)]
    pub save: bool,
}

/// An agent's `send_file`: what the owner sees it as, and its bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSend {
    /// Its file name.
    pub name: String,
    /// The name the owner sees; empty: its file name.
    #[serde(default)]
    pub title: String,
    /// Its bytes in base64; empty with a `path`.
    #[serde(default)]
    pub data: String,
    /// Where it is on the bots' computer: cooee reads it from there.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
}

/// An agent's `skill` proposal (#218): the skill, and the one it edits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillProposal {
    /// Its name, its folder's: lowercase letters, digits and `-`.
    pub name: String,
    /// One line on when to use it.
    pub description: String,
    /// The procedure.
    pub body: String,
    /// The name of the skill it edits; none: a new one.
    pub replaces: Option<String>,
}

/// What `update_persona` changes; nothing else, so it never names another persona.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PersonaUpdate {
    /// The new Character.
    pub character: Option<String>,
    /// The new Instructions.
    pub instructions: Option<String>,
}

/// What every own tool posts to `/mcp/agent/*` (with the thread's token as its bearer): the thread, and the tool's arguments as the agent gave them (free-form JSON, each route reads its own).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentAsk {
    /// The thread.
    pub thread: String,
    /// The tool's arguments.
    #[serde(default)]
    pub server: Value,
}
