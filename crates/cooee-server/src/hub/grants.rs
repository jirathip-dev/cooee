use cooee_core::{
    Thread,
    agents::{self, Agent},
    mcp::{self, Grant, Server},
};

use super::{Hub, HubError, Seed, refused};

#[cfg(test)]
mod tests;

pub(super) struct State {
    pub(super) mcp_key: String,
}

impl State {
    pub(super) fn open(seed: &Seed<'_>) -> Result<Self, HubError> {
        // Core's key: it remakes an empty or short `mcp.key`, so no thread's token is predictable.
        let path = seed.data.join("mcp.key");
        let mcp_key = mcp::key(&path).map_err(|e| refused(&path, &e))?;
        Ok(Self { mcp_key })
    }
}

impl Hub {
    pub fn persona(&self, id: &str) -> Agent {
        let list = agents::list(self.config_dir(), &self.data);
        list.into_iter().find(|a| a.id == id).unwrap_or_default()
    }

    /// Thread `id`, if `token` is its MCP token and it is open.
    #[expect(clippy::missing_errors_doc, reason = "#738: moved docs")]
    pub fn token_of(&self, id: &str, token: &str) -> Result<Thread, HubError> {
        let no = || {
            HubError::Refused(format!(
                "this MCP token isn't thread {id}'s, or the thread is closed"
            ))
        };
        if token != cooee_core::mcp::token(&self.areas.grants.mcp_key, id) {
            return Err(no());
        }
        let meta = self.thread(id).map_err(|_| no())?.0;
        if meta.closed {
            return Err(no());
        }
        Ok(meta)
    }

    /// The grant of thread `id`'s proxy for `server` (`token`: the thread's): its pick from its profile, the server on, resolved now.
    #[expect(clippy::missing_errors_doc, reason = "#738: moved docs")]
    pub fn grant(&self, id: &str, token: &str, server: &str) -> Result<Grant, HubError> {
        let (_, pick, s) = self.granted(id, token, server)?;
        mcp::grant_of(s, pick.tools, &self.data).map_err(HubError::Refused)
    }

    pub fn granted(
        &self,
        id: &str,
        token: &str,
        server: &str,
    ) -> Result<(Agent, mcp::Pick, Server), HubError> {
        let meta = self.token_of(id, token)?;
        let persona = self.persona(&meta.profile);
        let pick = persona.mcp.iter().find(|p| p.server == server).cloned();
        let pick = pick.ok_or_else(|| {
            HubError::Refused(format!(
                "thread {id}'s profile doesn't pick MCP server {server}"
            ))
        })?;
        let s = self
            .mcp()?
            .into_iter()
            .find(|s| s.name == server && s.enabled);
        let s =
            s.ok_or_else(|| HubError::Refused(format!("MCP server {server} is off or gone")))?;
        Ok((persona, pick, s))
    }

    /// Thread `id`'s proxy's `tools/call` of `tool` on `server`, checked again: the grant still holds and the tool is allowed.
    #[expect(clippy::missing_errors_doc, reason = "#738: moved docs")]
    pub fn call(
        &self,
        (id, token): (&str, &str),
        (server, tool): (&str, &str),
    ) -> Result<(), HubError> {
        let (persona, pick, _) = self.granted(id, token, server)?;
        if !pick.allows(tool) {
            return Err(HubError::Refused(format!(
                "tool {tool} isn't allowed in this thread (its profile's tools for {server})"
            )));
        }
        let folder = self.token_of(id, token)?.folder.unwrap_or_default();
        self.denied_tool(&persona, &folder, (server, tool))?;
        Ok(())
    }
}
