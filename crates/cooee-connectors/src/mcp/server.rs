use std::{collections::BTreeMap, path::Path};

use super::{AuthKind, COOEE, Server, Source, Vars, resolve, var};
use crate::connectors::{self, Auth, Client, HttpsUrl, Transport};

pub(super) fn q(v: &str) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

fn table(m: &BTreeMap<String, String>) -> String {
    let pairs: Vec<String> = m
        .iter()
        .map(|(k, v)| format!("{} = {}", q(k), q(v)))
        .collect();
    format!("{{ {} }}", pairs.join(", "))
}

impl Server {
    /// Checks it; an error names the key, never its value.
    pub fn check(&self) -> Result<(), String> {
        let n = &self.name;
        let ok = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_';
        if n.is_empty() || n.len() > 40 || !n.bytes().all(ok) || n == COOEE {
            return Err(format!(
                "mcp {n:?}: `name` must be lowercase letters, digits, - and _ (and not {COOEE})"
            ));
        }
        self.source()?;
        let words = self.args.iter().chain([&self.command, &self.url]);
        let words = words.filter(|w| !w.starts_with(['/', '~', '.']));
        if words.into_iter().any(|w| crate::redact(w) != *w) {
            return Err(format!(
                "mcp {n}: its command, args or url hold what looks like a token: put it in env or headers as `secret:<NAME>`"
            ));
        }
        for (what, m) in [("env", &self.env), ("headers", &self.headers)] {
            for (k, v) in m {
                let named = v.strip_prefix("secret:").or_else(|| v.strip_prefix("env:"));
                let key = if what == "env" {
                    var(k)
                } else {
                    !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                };
                if !key || !named.is_some_and(var) {
                    return Err(format!(
                        "mcp {n}: {what} {k}: only a reference, `secret:<NAME>` or `env:<NAME>`, never a value"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Where it comes from: a command, a catalogue entry or a typed URL.
    pub fn source(&self) -> Result<Source<'_>, String> {
        let n = &self.name;
        let typed = self.auth.is_some() || !self.issuer.is_empty() || !self.read.is_empty();
        let program = !self.command.is_empty() || !self.args.is_empty() || !self.env.is_empty();
        let web = !self.url.is_empty() || !self.headers.is_empty();
        if self.catalogue {
            if typed || program || web || self.kind != "stdio" {
                return Err(format!(
                    "mcp {n}: a catalogue server has only `name`, `catalogue` and `enabled`"
                ));
            }
            return connectors::entry(n)
                .map(Source::Catalogue)
                .ok_or_else(|| format!("mcp {n}: no catalogue entry is named {n}"));
        }
        let transport = match self.kind.as_str() {
            "stdio" if !self.command.is_empty() && !web && !typed => {
                return Ok(Source::Command {
                    command: &self.command,
                    args: &self.args,
                    env: &self.env,
                });
            }
            "stdio" => {
                return Err(format!(
                    "mcp {n}: a stdio server has a `command` (no url, headers, auth, issuer or read)"
                ));
            }
            "http" | "sse" if program || self.url.is_empty() => {
                return Err(format!(
                    "mcp {n}: an {} server has an http(s) `url` (no command, args or env)",
                    self.kind
                ));
            }
            "http" => Transport::Http,
            "sse" => Transport::Sse,
            k => return Err(format!("mcp {n}: type {k:?} isn't stdio, http or sse")),
        };
        let url = HttpsUrl::try_from(self.url.clone()).map_err(|e| format!("mcp {n}: url {e}"))?;
        Ok(Source::Typed {
            url,
            transport,
            auth: self.typed_auth()?,
            headers: &self.headers,
            read: &self.read,
        })
    }

    fn typed_auth(&self) -> Result<Auth, String> {
        let n = &self.name;
        Ok(match self.auth {
            Some(AuthKind::OAuth) => Auth::OAuth {
                issuer: Some(
                    HttpsUrl::try_from(self.issuer.clone())
                        .map_err(|e| format!("mcp {n}: auth = \"oauth\" needs its issuer: {e}"))?,
                ),
                scopes: Vec::new(),
                client: Client::Registered,
            },
            _ if !self.issuer.is_empty() => {
                return Err(format!("mcp {n}: `issuer` is for auth = \"oauth\" only"));
            }
            Some(AuthKind::Token) => Auth::Token {
                header: "Authorization".to_owned(),
                prefix: "Bearer ".to_owned(),
                help: String::new(),
            },
            Some(AuthKind::None) | None => Auth::None,
        })
    }

    /// What `stdio`, `http` or `sse` runs: the command line, or the URL, exactly.
    #[must_use]
    pub fn shown(&self) -> String {
        if self.kind != "stdio" {
            return self.url.clone();
        }
        let word = |w: &String| {
            if !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_./:=@+,".contains(&b))
            {
                w.clone()
            } else {
                format!("'{}'", w.replace('\'', r"'\''"))
            }
        };
        let words: Vec<String> = [&self.command]
            .into_iter()
            .chain(&self.args)
            .map(word)
            .collect();
        words.join(" ")
    }

    /// Its env and headers with each reference resolved, in memory.
    pub fn resolved(&self, data: &Path) -> Result<(Vars, Vars), String> {
        let all = |m: &BTreeMap<String, String>| -> Result<Vars, String> {
            m.iter()
                .map(|(k, v)| {
                    Ok((
                        k.clone(),
                        resolve(v, data).map_err(|e| format!("mcp {}: {k}: {e}", self.name))?,
                    ))
                })
                .collect()
        };
        Ok((all(&self.env)?, all(&self.headers)?))
    }

    pub(super) fn toml(&self) -> String {
        let provides = (!self.provides.is_empty()).then(|| {
            let list = serde_json::to_string(&self.provides).unwrap_or_default();
            format!("\nprovides = {list}")
        });
        let provides = provides.unwrap_or_default();
        if self.catalogue {
            return format!(
                "name = {}\ncatalogue = true\nenabled = {}{provides}",
                q(&self.name),
                self.enabled
            );
        }
        let mut lines = vec![
            format!("name = {}", q(&self.name)),
            format!("type = {}", q(&self.kind)),
        ];
        if !self.command.is_empty() {
            lines.push(format!("command = {}", q(&self.command)));
            lines.push(format!(
                "args = {}",
                serde_json::to_string(&self.args).unwrap_or_default()
            ));
        }
        if !self.url.is_empty() {
            lines.push(format!("url = {}", q(&self.url)));
        }
        for (k, m) in [("env", &self.env), ("headers", &self.headers)] {
            if !m.is_empty() {
                lines.push(format!("{k} = {}", table(m)));
            }
        }
        let auth = self.auth.map(|a| match a {
            AuthKind::None => "none",
            AuthKind::Token => "token",
            AuthKind::OAuth => "oauth",
        });
        lines.extend(auth.map(|a| format!("auth = {}", q(a))));
        if !self.issuer.is_empty() {
            lines.push(format!("issuer = {}", q(&self.issuer)));
        }
        if !self.read.is_empty() {
            let read = serde_json::to_string(&self.read).unwrap_or_default();
            lines.push(format!("read = {read}"));
        }
        lines.push(format!("enabled = {}", self.enabled));
        lines.join("\n") + &provides
    }
}
