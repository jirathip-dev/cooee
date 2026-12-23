use super::{Agent, avatar, show};
use crate::mcp;

/// Checks `a`'s name, agent, avatar, policy and env (a value that looks like a token must be a `secret:` reference); an error names the key, never a value.
pub fn check(a: &Agent) -> Result<(), String> {
    if a.name.trim().is_empty() || a.agent.is_empty() {
        return Err("`name` and `agent` are needed".to_owned());
    }
    if a.avatar.as_deref().is_some_and(|url| !avatar(url)) {
        return Err("`avatar` isn't an image URL or a sprite id".to_owned());
    }
    if a.policy
        .as_deref()
        .is_some_and(|p| !["ask", "allow", "deny"].contains(&p))
    {
        return Err("`policy` isn't ask, allow or deny".to_owned());
    }
    if a.cards
        .as_deref()
        .is_some_and(|b| b != show::NONE && show::kit(b).is_none())
    {
        let names = show::NAMES.join(", ");
        return Err(format!("`cards` isn't one of {names} or {}", show::NONE));
    }
    super::route::check_route(a)?;
    for (k, v) in &a.env {
        let inline = match v.strip_prefix("secret:") {
            Some(name) => !mcp::var(name),
            None => crate::redact(v) != *v,
        };
        if !mcp::var(k) || inline {
            return Err(format!(
                "env {k}: a variable name, and a secret as `secret:<NAME>`, never inline"
            ));
        }
    }
    Ok(())
}
