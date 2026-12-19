use std::{
    fs,
    io::{self, Read, Write},
    net::TcpStream,
    path::Path,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Pick, Server, Source, Vars};
use crate::agents::Agent;

/// What a thread's proxy does with a server: run a command on the Mac, or pipe the agent's lines to cooee.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[expect(missing_docs, reason = "each names what the proxy does")]
pub enum Grant {
    Run(Child),
    Pipe,
}

/// A command server, resolved, and the tools it may offer (none: all).
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Child {
    /// Its program.
    pub command: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// Its variables, resolved.
    pub env: Vars,
    /// The allowed tools; none: all.
    pub tools: Option<Vec<String>>,
}

/// The variable that carries cooee's URL and the thread's token.
pub const VAR: &str = "COOEE_MCP";

/// The token of `thread` under cooee's key.
#[must_use]
pub fn token(key: &str, thread: &str) -> String {
    crate::sha256(format!("{key}:{thread}").as_bytes())
}

/// cooee's MCP key at `path` (`mcp.key`): made once (32 random bytes, hashed), owner-only, and read back exactly as
/// stored (a trailing newline too) so every thread's token stays the same across upgrades; made again only when
/// the file is empty or too short to be one, whose tokens could be guessed. A lock beside it (`mcp.key.lock`,
/// owner-only) lets only one of two cooees starting together make it.
pub fn key(path: &Path) -> io::Result<String> {
    let read = || {
        fs::read_to_string(path)
            .ok()
            .filter(|k| k.trim().len() >= 64)
    };
    if let Some(k) = read() {
        return Ok(k);
    }
    let lock = crate::bytes::lock_file(path)?;
    lock.lock()?;
    if let Some(k) = read() {
        return Ok(k);
    }
    let k = crate::sha256(&crate::random(32)?);
    crate::write_private(path, k.as_bytes())?;
    Ok(k)
}

/// The grant for server `s` with `tools` allowed: a command runs on the Mac with its env resolved now; any other
/// is piped through cooee.
pub fn grant_of(s: Server, tools: Option<Vec<String>>, data: &Path) -> Result<Grant, String> {
    let (env, _) = s.resolved(data)?;
    if !matches!(s.source()?, Source::Command { .. }) {
        return Ok(Grant::Pipe);
    }
    Ok(Grant::Run(Child {
        command: s.command,
        args: s.args,
        env,
        tools,
    }))
}

/// Thread `thread` of `persona` may use `server`: its pick of it, and the registry's server, on.
pub fn granted(
    persona: &Agent,
    servers: Vec<Server>,
    (thread, server): (&str, &str),
) -> Result<(Pick, Server), String> {
    let pick = persona.mcp.iter().find(|p| p.server == server).cloned();
    let pick =
        pick.ok_or_else(|| format!("thread {thread}'s profile doesn't pick MCP server {server}"))?;
    let s = servers
        .into_iter()
        .find(|s| s.name == server && s.enabled)
        .ok_or_else(|| format!("MCP server {server} is off or gone"))?;
    Ok((pick, s))
}

/// Whether `pick` lets `tool` of `server` run in this thread.
pub fn allowed(pick: &Pick, (server, tool): (&str, &str)) -> Result<(), String> {
    if pick.allows(tool) {
        Ok(())
    } else {
        Err(format!(
            "tool {tool} isn't allowed in this thread (its profile's tools for {server})"
        ))
    }
}

pub(super) fn ask(path: &str, body: &Value) -> Result<Value, String> {
    serde_json::from_str(&said(path, body)?).map_err(|e| e.to_string())
}

pub(super) fn said(path: &str, body: &Value) -> Result<String, String> {
    let var = crate::env_var(VAR)
        .and_then(|v| v.into_string().ok())
        .ok_or_else(|| format!("{VAR} isn't set: run me as a thread's MCP server"))?;
    post(&var, path, body)
}

pub(super) fn post(var: &str, path: &str, body: &Value) -> Result<String, String> {
    let (url, token) = var
        .split_once(' ')
        .ok_or(format!("{VAR} is `<url> <token>`"))?;
    let (host, path) = target(url, path)?;
    let body = body.to_string();
    let mut s = TcpStream::connect(host).map_err(|e| format!("cooee at {url}: {e}"))?;
    s.set_read_timeout(Some(Duration::from_secs(630)))
        .map_err(|e| e.to_string())?;
    let head = format!(
        "POST {path} HTTP/1.0\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    s.write_all((head + &body).as_bytes())
        .map_err(|e| e.to_string())?;
    let mut out = String::new();
    s.read_to_string(&mut out).map_err(|e| e.to_string())?;
    let (head, text) = out.split_once("\r\n\r\n").unwrap_or((&out, ""));
    if head.split(' ').nth(1).is_some_and(|c| c.starts_with('2')) {
        Ok(text.to_owned())
    } else {
        Err(text.trim().to_owned())
    }
}

/// The host to reach `url` at, and `path` below its base (`http://127.0.0.1:4747/api/v1` + `/mcp/agent/x`).
fn target<'a>(url: &'a str, path: &str) -> Result<(&'a str, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or("cooee's URL is http://host:port")?;
    let (host, base) = rest.split_once('/').unwrap_or((rest, ""));
    let base = base.trim_end_matches('/');
    let path = if base.is_empty() {
        path.to_owned()
    } else {
        format!("/{base}{path}")
    };
    Ok((host, path))
}

pub(super) fn grant(server: &str, thread: &str) -> Result<Grant, String> {
    let g = ask(
        "/mcp/agent/grant",
        &json!({ "thread": thread, "server": server }),
    )?;
    serde_json::from_value(g).map_err(|e| e.to_string())
}

#[cfg(test)]
mod target_tests {
    use super::target;

    #[test]
    fn a_call_goes_below_the_urls_base_path() {
        let at = |url| target(url, "/mcp/agent/grant").unwrap();
        assert_eq!(
            at("http://127.0.0.1:1/api/v1"),
            ("127.0.0.1:1", "/api/v1/mcp/agent/grant".to_owned())
        );
        assert_eq!(
            at("http://127.0.0.1:1/api/v1/"),
            ("127.0.0.1:1", "/api/v1/mcp/agent/grant".to_owned())
        );
        assert_eq!(
            at("http://127.0.0.1:1"),
            ("127.0.0.1:1", "/mcp/agent/grant".to_owned())
        );
        assert!(target("https://x", "/y").is_err());
    }
}
