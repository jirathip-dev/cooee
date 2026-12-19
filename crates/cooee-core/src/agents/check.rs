use super::{Agent, avatar, show};
use crate::mcp;

impl Agent {
    /// Checks its name, agent, avatar, policy and env (a value that looks like a token must be a `secret:` reference); an error names the key, never a value.
    pub fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() || self.agent.is_empty() {
            return Err("`name` and `agent` are needed".to_owned());
        }
        if self.avatar.as_deref().is_some_and(|a| !avatar(a)) {
            return Err("`avatar` isn't an image URL or a sprite id".to_owned());
        }
        if self
            .policy
            .as_deref()
            .is_some_and(|p| !["ask", "allow", "deny"].contains(&p))
        {
            return Err("`policy` isn't ask, allow or deny".to_owned());
        }
        if self
            .cards
            .as_deref()
            .is_some_and(|b| b != show::NONE && show::kit(b).is_none())
        {
            let names = show::NAMES.join(", ");
            return Err(format!("`cards` isn't one of {names} or {}", show::NONE));
        }
        self.check_route()?;
        for (k, v) in &self.env {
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
}
