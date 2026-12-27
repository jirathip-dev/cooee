use std::{path::PathBuf, sync::Arc};

use cooee_core::{Config, agents::Agent, routines::runtime::Runner};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::hub::{Hub, HubError, Me};

mod tools;

type Run = fn(&Desk, &Me, Value) -> Result<String, HubError>;

pub(crate) struct Tool(pub &'static str, pub fn(&Hub) -> Value, pub Run);

mod prelude {
    pub(crate) use serde::Deserialize;
    pub(crate) use serde_json::{Value, json};

    pub(crate) use super::{Desk, Tool, no, parse, strict};
    pub(crate) use crate::hub::{Hub, HubError, Me};
}

/// What Chief's tools (#664) work on: the hub, the routines' runner, the config and its folders.
pub struct Desk {
    /// The threads.
    pub hub: Arc<Hub>,
    /// The routines.
    pub runner: Arc<Runner<Hub>>,
    /// The config as the server loaded it.
    pub config: Arc<Config>,
    /// The data folder.
    pub data: PathBuf,
    /// The config folder.
    pub dir: PathBuf,
}

impl Desk {
    pub(crate) fn personas(&self) -> Vec<Agent> {
        cooee_core::agents::list(Some(&self.dir), &self.data)
    }

    pub(crate) fn persona(&self, id: &str) -> Result<Agent, HubError> {
        if id == cooee_core::chief::ID {
            return no("IS_CHIEF", "Chief edits itself with update_persona");
        }
        let found = self.personas().into_iter().find(|a| a.id == id);
        found.ok_or_else(|| HubError::Refused(format!("NO_PERSONA: no persona {id}")))
    }
}

pub(crate) fn no<T>(code: &str, why: &str) -> Result<T, HubError> {
    Err(HubError::Refused(format!("{code}: {why}")))
}

pub(crate) fn parse<T: DeserializeOwned>(args: Value) -> Result<T, HubError> {
    serde_json::from_value(args).map_err(|e| HubError::Refused(format!("BAD_ARGS: {e}")))
}

pub(crate) fn strict<T: DeserializeOwned>(args: Value) -> Result<T, HubError> {
    let unknown = cooee_core::unknown_keys::<T>(args.clone())
        .map_err(|e| HubError::Refused(format!("BAD_ARGS: {e}")))?;
    if let Some(k) = unknown.first() {
        return no("BAD_ARGS", &format!("unknown field `{k}`"));
    }
    parse(args)
}

fn wider() -> Value {
    json!({ "name": "history", "description": "Search a persona's past threads (yours, or persona's; query: words; at most 5 hits), or read any thread (thread: its ref; paged with before).",
        "inputSchema": { "type": "object", "properties": {
            "query": { "type": "string" }, "thread": { "type": "string" },
            "persona": { "type": "string", "description": "another persona's id: search its threads" },
            "before": { "type": "integer" }, "limit": { "type": "integer", "description": "fewer hits, at most 5" }
        } }
    })
}

pub fn list(hub: &Hub, thread: &str, token: &str) -> Vec<Value> {
    if hub.chief_of(thread, token).is_err() {
        return Vec::new();
    }
    let mine = tools::ALL.iter().map(|t| (t.1)(hub));
    mine.chain([wider()]).collect()
}

pub fn call(d: &Desk, (thread, token): (&str, &str), ask: &Value) -> Result<String, HubError> {
    let me = d.hub.chief_of(thread, token)?;
    let name = ask.get("tool").and_then(Value::as_str).unwrap_or_default();
    let Some(tool) = tools::ALL.iter().find(|t| t.0 == name) else {
        return no("NO_TOOL", &format!("Chief has no tool {name}"));
    };
    (tool.2)(d, &me, ask.get("arguments").cloned().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cooee_core::{agents::Agent, chief::Access};

    #[test]
    fn a_misspelt_key_deep_in_a_tool_s_arguments_is_refused() {
        let pick = |key: &str| json!({ "mcp": [{ "server": "gh", key: ["read"] }] });
        assert!(strict::<Access>(pick("tools")).is_ok());
        let why = strict::<Access>(pick("tool")).unwrap_err().to_string();
        assert!(
            why.contains("BAD_ARGS") && why.contains("mcp[0].tool"),
            "{why}"
        );
        let agent = json!({ "purpose": { "role": "r", "use": "u", "for": "x" } });
        assert!(strict::<Agent>(agent).is_err());
    }
}
