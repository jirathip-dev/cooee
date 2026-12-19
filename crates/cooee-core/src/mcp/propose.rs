use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use super::{COOEE, Server, VAR, token};
use crate::{Body, Card, shed_proto::ApprovalOption};

/// A keep-running card's option that keeps it.
pub const KEEP: &str = "keep";
/// A keep-running card's option that stops it.
pub const STOP: &str = "stop";

/// An agent's `propose_server` (#56): a server for the registry, and why.
#[derive(Debug, Deserialize)]
pub struct Proposal {
    /// Its name.
    pub name: String,
    /// `stdio`, `http` or `sse`.
    #[serde(rename = "type", default)]
    pub kind: String,
    /// A stdio server's program.
    #[serde(default)]
    pub command: String,
    /// Its arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// An http or sse server's URL.
    #[serde(default)]
    pub url: String,
    /// What the owner gets from it.
    #[serde(default)]
    pub why: String,
}

impl Proposal {
    /// The server it would add: switched off, with no variables or headers (the Mac adds those).
    #[must_use]
    pub fn server(self) -> Server {
        Server {
            name: self.name,
            kind: self.kind,
            command: self.command,
            args: self.args,
            url: self.url,
            enabled: false,
            ..Server::default()
        }
    }

    /// Its card's line (`add MCP server web (stdio): why`), its exact command or URL, and the server, once it checks
    /// and `registry` has none of its name; nothing runs.
    pub fn checked(self, registry: &[Server]) -> Result<(String, String, Server), String> {
        let why: String = self.why.trim().chars().take(300).collect();
        let s = self.server();
        s.check()?;
        if registry.iter().any(|o| o.name == s.name) {
            return Err(format!("there is an MCP server {} already", s.name));
        }
        let tool = format!("add MCP server {} ({}): {why}", s.name, s.kind);
        let shown = s.shown();
        Ok((tool, shown, s))
    }
}

/// A proposal's approval item: `tool`, its form (`mcp`, `routine`, `tool`, `keep`) and detail, and its `options`
/// as `(id, name)`; Approve (`mcp`, `routine`) needs Face ID ([`crate::Item::proof`]).
#[must_use]
pub fn card((tool, form, detail): (String, &str, String), options: &[(&str, &str)]) -> Body {
    let option = |(o, name): &(&str, &str)| ApprovalOption {
        id: (*o).to_owned(),
        name: (*name).to_owned(),
        kind: String::new(),
    };
    Body::Approval {
        tool,
        options: options.iter().map(option).collect(),
        tapped: None,
        chosen: None,
        card: Card {
            form: Some(form.to_owned()),
            detail: Some(detail),
            ..Card::default()
        },
    }
}

/// The MCP servers a thread's agent launches with: cooee's own, then each picked server through `exe`'s proxy, all
/// reaching cooee at `url` with the thread's token; a picked server that is off, or whose references don't
/// resolve, refuses the launch.
pub fn entries(
    (thread, url, exe): (&str, &str, &str),
    (servers, picked): (&[Server], &[String]),
    (data, key): (&Path, &str),
) -> Result<Vec<Value>, String> {
    let picked: Vec<&Server> = servers
        .iter()
        .filter(|s| picked.contains(&s.name))
        .collect();
    for s in &picked {
        if !s.enabled {
            return Err(format!(
                "MCP server {} is off: settings › mcp servers",
                s.name
            ));
        }
        s.resolved(data)?;
    }
    let var = json!([{ "name": VAR, "value": format!("{url} {}", token(key, thread)) }]);
    let entry = |name: &str, args: &[&str]| json!({ "name": name, "command": exe, "args": args, "env": var });
    let mut all = vec![entry(COOEE, &["mcp", "serve", "--thread", thread])];
    all.extend(
        picked
            .iter()
            .map(|s| entry(&s.name, &["mcp", "proxy", &s.name, "--thread", thread])),
    );
    Ok(all)
}

/// What a persona's first reply says when servers it expects (`wanted`) aren't in the registry; empty when all are.
#[must_use]
pub fn unconnected(servers: &[Server], wanted: &[String]) -> String {
    let missing: Vec<&str> = wanted
        .iter()
        .filter(|n| !servers.iter().any(|s| &s.name == *n))
        .map(String::as_str)
        .collect();
    if missing.is_empty() {
        String::new()
    } else {
        format!(
            "These MCP servers you expect aren't connected yet: {}. Before anything else, your first reply tells \
             the owner to connect each one by that name in Settings › MCP servers (or `cooee mcp add`); until \
             then you can't use it.",
            missing.join(", ")
        )
    }
}
