//! The MCP server registry (`[[mcp]]`, #56): its servers (a command, a catalogue entry or a typed URL), only ever
//! holding references to secrets; a persona's picks; cooee's own MCP server and the per-thread proxy agents run
//! (`cooee mcp serve`, `cooee mcp proxy`); and an agent's `propose_server` card.

mod grant;
mod own;
mod propose;
mod proxy;
mod rpc;
mod save;
mod server;
#[cfg(test)]
mod tests;
mod tools;
mod upstream;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use grant::{Child, Grant, VAR, allowed, grant_of, granted, key, token};
pub use own::serve;
pub use propose::{KEEP, Proposal, STOP, card, entries, unconnected};
pub use proxy::proxy;
pub(crate) use rpc::unbatched;
pub use rpc::{error, only};
pub use save::{add, edit, load, resolve, save, set_secret};

use crate::connectors::{Auth, Entry, HttpsUrl, Transport};

/// The name of cooee's own MCP server, attached to every thread (`propose_server`).
pub const COOEE: &str = "cooee";

const fn yes() -> bool {
    true
}

fn stdio() -> String {
    "stdio".to_owned()
}

/// One `[[mcp]]` entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    /// Its name: lowercase letters, digits, `-` and `_`.
    pub name: String,
    /// `stdio` (the default), `http` or `sse`.
    #[serde(rename = "type", default = "stdio")]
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
    /// A stdio server's variables: each value `secret:<NAME>` or `env:<NAME>`.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// An http or sse server's headers, as `env`.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// Whether profiles may use it (default on; one an agent or the phone added starts off).
    #[serde(default = "yes")]
    pub enabled: bool,
    /// It is the catalogue entry of its name (`connectors/<name>.toml`).
    #[serde(default)]
    pub catalogue: bool,
    /// A typed URL's sign-in: `none` (the default), `token` or `oauth`.
    #[serde(default)]
    pub auth: Option<AuthKind>,
    /// A typed URL's sign-in server, for `auth = "oauth"`.
    #[serde(default)]
    pub issuer: String,
    /// A typed URL's tools the owner marked reads; the rest ask.
    #[serde(default)]
    pub read: Vec<String>,
    /// The harness built-ins it stands in for, which a persona that picks it has off (#503).
    #[serde(default)]
    pub provides: Vec<Provides>,
}

/// A harness built-in a server stands in for (`provides`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
#[expect(missing_docs, reason = "each names its built-in")]
pub enum Provides {
    Web,
    Browser,
}

/// A typed URL's `auth`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
#[expect(missing_docs, reason = "each names its sign-in")]
pub enum AuthKind {
    None,
    Token,
    #[serde(rename = "oauth")]
    OAuth,
}

/// Variables or headers by name, each a reference.
pub type Refs = BTreeMap<String, String>;

/// Where a server comes from, what the rest of the code reads ([`Server::source`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(missing_docs, reason = "each names its source")]
pub enum Source<'a> {
    Command {
        command: &'a str,
        args: &'a [String],
        env: &'a Refs,
    },
    Catalogue(&'static Entry),
    Typed {
        url: HttpsUrl,
        transport: Transport,
        auth: Auth,
        headers: &'a Refs,
        read: &'a [String],
    },
}

/// A profile's pick (`[[mcp]]` in its file): a server, and the tools it may use (none: all).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    /// The server's name.
    pub server: String,
    /// The allowed tools; none: every tool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    /// The account it calls as; none: a server with no sign-in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl Pick {
    /// Whether it lets `tool` run.
    #[must_use]
    pub fn allows(&self, tool: &str) -> bool {
        self.tools
            .as_ref()
            .is_none_or(|t| t.iter().any(|t| t == tool))
    }
}

/// Whether `name` is a variable's name: letters, digits and `_`, not starting with a digit.
#[must_use]
pub fn var(name: &str) -> bool {
    name.bytes().next().is_some_and(|b| !b.is_ascii_digit())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Variables or headers, `K=V`.
pub type Vars = Vec<(String, String)>;

/// Checks a registry: each server, and each name once.
pub fn check(servers: &[Server]) -> Result<(), String> {
    for (i, s) in servers.iter().enumerate() {
        s.check()?;
        if servers.iter().take(i).any(|o| o.name == s.name) {
            return Err(format!(
                "mcp {}: there are two servers of that name",
                s.name
            ));
        }
    }
    Ok(())
}
