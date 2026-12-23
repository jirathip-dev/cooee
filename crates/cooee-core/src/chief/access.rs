//! The cards Chief proposes on the MCP registry (remove, turn on or off) and on a persona's access (variables, MCP picks).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Carded, Change, text};
use crate::{
    agents::{self, Agent},
    disk,
    mcp::{Pick, Server},
};

/// What Chief asks to change in a persona's access, each given replaced whole: carded.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Access {
    /// Its variables: plain text, or `secret:<NAME>`.
    pub env: Option<BTreeMap<String, String>>,
    /// Its MCP picks.
    pub mcp: Option<Vec<Pick>>,
}

#[derive(Serialize)]
struct Launch<'a> {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    env: &'a BTreeMap<String, String>,
    #[serde(skip_serializing_if = "<[Pick]>::is_empty")]
    mcp: &'a [Pick],
}

fn server<'a>(list: &'a [Server], name: &str) -> Result<&'a Server, String> {
    let s = list.iter().find(|s| s.name == name);
    s.ok_or_else(|| format!("NO_SERVER: no MCP server {name}"))
}

impl Carded {
    /// Removes MCP server `name` of `list`, picked by none of `personas`.
    pub fn mcp_remove(list: &[Server], personas: &[Agent], name: &str) -> Result<Self, String> {
        let s = server(list, name)?;
        let using = personas
            .iter()
            .find(|p| p.mcp.iter().any(|k| k.server == name));
        if let Some(p) = using {
            return Err(format!(
                "IN_USE: {} picks {name}: change its access first",
                p.id
            ));
        }
        Ok(Self {
            change: Change::McpRemove(name.to_owned()),
            title: format!("remove MCP server {name}"),
            detail: s.shown(),
        })
    }

    /// Turns MCP server `name` of `list` on or off.
    pub fn mcp_switch(list: &[Server], name: &str, on: bool) -> Result<Self, String> {
        let s = server(list, name)?;
        let word = if on { "on" } else { "off" };
        if s.enabled == on {
            return Err(format!("MCP server {name} is {word} already"));
        }
        Ok(Self {
            change: Change::McpSwitch(name.to_owned(), on),
            title: format!("turn {word} MCP server {name}"),
            detail: format!(
                "[[mcp]] {name}\n-enabled = {}\n+enabled = {on}\n{}",
                !on,
                s.shown()
            ),
        })
    }

    /// Sets persona `old`'s variables and MCP picks (of `servers`), each given; the card is `agent.toml`'s diff.
    pub fn access(
        config: &std::path::Path,
        old: &Agent,
        ask: Access,
        servers: &[Server],
    ) -> Result<Self, String> {
        let new = Agent {
            env: ask.env.unwrap_or_else(|| old.env.clone()),
            mcp: ask.mcp.unwrap_or_else(|| old.mcp.clone()),
            ..old.clone()
        };
        if let Some(p) = new.mcp.iter().find(|p| server(servers, &p.server).is_err()) {
            return Err(format!("NO_SERVER: no MCP server {}", p.server));
        }
        agents::check(&new)?;
        let launch = |a: &'_ Agent| {
            text(&Launch {
                env: &a.env,
                mcp: &a.mcp,
            })
        };
        let (was, now) = (launch(old)?, launch(&new)?);
        let path = agents::home(config, &old.id)
            .map_err(|e| e.to_string())?
            .path()
            .join("agent.toml");
        let title = format!("change {}'s variables or MCP servers", old.id);
        Self::file(&path, title, |t| {
            disk::patch(t, &was, &now).map_err(|e| e.to_string())
        })
    }
}
