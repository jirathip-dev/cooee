use serde_json::{Value, json};

use super::{Auth, Connectors, Entry, Target, Tools, accounts::State, calls};
use crate::{
    agents::Agent,
    mcp::{Pick, Server, Source},
};

type Shown<'a> = (
    String,
    Option<&'a Entry>,
    (&'static str, String, &'static str),
);

const fn auth_kind(a: &Auth) -> &'static str {
    match a {
        Auth::None => "none",
        Auth::Token { .. } => "token",
        Auth::OAuth { .. } => "oauth",
    }
}

fn shown(e: &Entry) -> Shown<'_> {
    let url = match &e.target {
        Target::Url { url, .. } | Target::Builtin { url, .. } => url.as_str().to_owned(),
    };
    let how = ("catalogue", url, auth_kind(&e.auth));
    (e.name.as_str().to_owned(), Some(e), how)
}

fn row(
    (name, e, (source, url, auth)): Shown<'_>,
    tools: &Tools,
    (enabled, accounts): (bool, Vec<Value>),
) -> Value {
    let host = url
        .split_once("://")
        .map_or("", |(_, r)| r.split('/').next().unwrap_or_default());
    json!({
        "name": name, "label": e.map_or(name.as_str(), |e| &e.label),
        "publisher": e.map_or("", |e| &e.publisher), "source": source, "reviewed": e.is_some(),
        "host": host, "leaves": e.map_or("", |e| &e.leaves), "checked": e.map(|e| e.reviewed.to_string()),
        "auth": auth, "enabled": enabled, "accounts": accounts,
        "tools": { "read": tools.read, "write": tools.write, "never": tools.never },
    })
}

fn source(s: &Server) -> Shown<'_> {
    match s.source() {
        Ok(Source::Catalogue(e)) => shown(e),
        Ok(Source::Typed { url, auth, .. }) => (
            s.name.clone(),
            None,
            ("typed", url.as_str().to_owned(), auth_kind(&auth)),
        ),
        Ok(Source::Command { .. }) | Err(_) => {
            (s.name.clone(), None, ("command", String::new(), "none"))
        }
    }
}

impl Connectors {
    /// The Connectors sheet: the catalogue, and each registry server with its accounts and the personas that use
    /// each.
    pub fn list(&self, servers: &[Server], personas: &[Agent]) -> Result<Value, String> {
        let file = self.load()?;
        let catalogue: Vec<Value> = super::catalogue()
            .iter()
            .map(|e| row(shown(e), &e.tools, (false, Vec::new())))
            .collect();
        let mut connectors = Vec::new();
        for s in servers {
            let used = |account: &str| -> Vec<&str> {
                let pick = |m: &Pick| m.server == s.name && m.account.as_deref() == Some(account);
                personas
                    .iter()
                    .filter(|p| p.mcp.iter().any(pick))
                    .map(|p| p.name.as_str())
                    .collect()
            };
            let accounts = file
                .accounts
                .iter()
                .filter(|a| a.connector == s.name)
                .map(|a| {
                    let (state, why) = match &a.state {
                        State::SignedIn => ("signed_in", None),
                        State::NeedsSignIn { why } => ("needs_sign_in", Some(why)),
                    };
                    json!({ "name": a.name, "state": state, "why": why, "scopes": a.scopes, "since": a.since,
                            "personas": used(&a.name) })
                })
                .collect();
            connectors.push(row(source(s), &calls::tools(s), (s.enabled, accounts)));
        }
        Ok(json!({ "catalogue": catalogue, "connectors": connectors }))
    }
}
