use std::path::Path;

use super::Agent;
use crate::{mcp, provider::Builtin};

/// Variables, `K=V`.
pub type Vars = Vec<(String, String)>;

/// `a`'s env split into plain variables and secret ones, each secret read from [`crate::secrets::get`], and its persona's saved secrets (#163) among the secret ones; each noted as used (#1043).
pub fn env(a: &Agent, data: &Path) -> Result<(Vars, Vars), String> {
    let (mut plain, mut secret) = (Vec::new(), Vec::new());
    for (k, v) in &a.env {
        match v.strip_prefix("secret:") {
            Some(name) => {
                let needs = format!("agent {} needs secret {name}", a.id);
                let value = crate::secrets::get(data, name)
                    .map_err(|e| format!("{needs}: {e}"))?
                    .ok_or_else(|| format!("{needs}: it isn't saved"))?;
                crate::secrets::used(data, name, &a.id).ok();
                secret.push((k.clone(), value));
            }
            None => plain.push((k.clone(), v.clone())),
        }
    }
    let saved = crate::secrets::of_persona(data, &a.id)
        .map_err(|e| format!("agent {}'s saved secrets: {e}", a.id))?;
    for (var, _) in &saved {
        crate::secrets::used(data, &crate::secrets::persona(&a.id, var), &a.id).ok();
    }
    secret.extend(saved);
    Ok((plain, secret))
}

/// The harness built-ins its sessions turn off (#503): every one cooee replaces; web once a pick provides it.
#[must_use]
pub fn off(a: &Agent, registry: &[mcp::Server]) -> Vec<Builtin> {
    let picked = |s: &&mcp::Server| s.enabled && a.connectors().any(|p| p.server == s.name);
    let mut off = vec![
        Builtin::Browser,
        Builtin::Memory,
        Builtin::SubAgents,
        Builtin::Skills,
    ];
    let web = registry
        .iter()
        .filter(picked)
        .any(|s| s.provides.contains(&mcp::Provides::Web));
    off.extend(web.then_some(Builtin::Web));
    off
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_goes_off_only_once_an_enabled_pick_provides_it() {
        let server = |name: &str, enabled: bool| mcp::Server {
            name: name.to_owned(),
            enabled,
            provides: vec![mcp::Provides::Web],
            ..mcp::Server::default()
        };
        let pick = |server: &str| mcp::Pick {
            server: server.to_owned(),
            tools: None,
            account: None,
        };
        let base = [
            Builtin::Browser,
            Builtin::Memory,
            Builtin::SubAgents,
            Builtin::Skills,
        ];
        let registry = [server("search", true), server("old", false)];
        let mut a = Agent::default();
        assert_eq!(off(&a, &registry), base);
        a.mcp = vec![pick("old")];
        assert_eq!(
            off(&a, &registry),
            base,
            "a disabled server provides nothing"
        );
        a.mcp = vec![pick("search")];
        let mut all = base.to_vec();
        all.push(Builtin::Web);
        assert_eq!(off(&a, &registry), all);
        a.unknown = vec!["mcp[0].tool".to_owned()];
        assert_eq!(
            off(&a, &registry),
            base,
            "a pick that is off provides nothing"
        );
    }
}
