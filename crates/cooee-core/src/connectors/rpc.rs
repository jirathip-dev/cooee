use std::sync::Arc;

use serde_json::Value;

use super::{
    Auth, Connectors, IDLE, builtin,
    calls::{Decision, Permit, Raise, decide, offered},
    discover::{self, Way},
    lock,
    upstream::Session,
};
use crate::{
    agents::Agent,
    mcp::{Pick, Server, error, only, unbatched},
};

/// One thread's JSON-RPC message to a remote server it was granted: who calls, through which pick, and the
/// server's two hooks into the thread (the grant check again for a `tools/call`, and its cards).
pub struct Call<'a> {
    /// The thread.
    pub thread: &'a str,
    /// Its persona.
    pub persona: &'a Agent,
    /// Its persona's pick of the server.
    pub pick: &'a Pick,
    /// The server, on.
    pub server: &'a Server,
    /// Checks a `tools/call` of a tool again: the grant still holds, the pick allows it, no rule denies it.
    pub check: &'a dyn Fn(&str) -> Result<(), String>,
    /// Raises a write call's card.
    pub raise: Raise<'a>,
}

impl Connectors {
    fn headers(&self, s: &Server, account: Option<&str>, now: u64) -> Result<Vec<String>, String> {
        let (_, _, auth) = discover::target(s)?;
        let (_, refs) = s.resolved(&self.data)?;
        let mut all: Vec<String> = refs.iter().map(|(k, v)| format!("{k}: {v}")).collect();
        if !matches!(auth, Auth::None) {
            let account =
                account.ok_or_else(|| format!("{}: the pick names no account", s.name))?;
            let (k, v) = self.credential(s, account, now)?;
            all.push(format!("{k}: {v}"));
        }
        Ok(all)
    }

    fn gate(&self, c: &Call<'_>, msg: &Value, now: u64) -> Result<(), String> {
        let server = c.server.name.as_str();
        let tool = msg
            .pointer("/params/name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let args = msg
            .pointer("/params/arguments")
            .cloned()
            .unwrap_or_default();
        (c.check)(tool).and_then(|()| match decide(c.server, tool) {
            Decision::Allow => Ok(()),
            Decision::Ask => {
                let key = Permit {
                    thread: c.thread.to_owned(),
                    server: server.to_owned(),
                    tool: tool.to_owned(),
                    args: args.to_string(),
                };
                self.ask(c.raise, (c.persona, c.pick), &key, now)
            }
            Decision::Deny => Err(format!("tool {tool} isn't offered")),
        })
    }

    /// Forwards thread `c`'s message `msg` to its remote server (or answers it as a built-in): a `tools/call` is
    /// checked and, for a write, asked about first (a batch is refused, so none slips past); a `tools/list` keeps
    /// only the pick's tools, never a never. A session no call used for half an hour is let go.
    pub fn rpc(&self, c: &Call<'_>, msg: &Value, now: u64) -> Result<Vec<Value>, String> {
        if let Some(refused) = unbatched(msg) {
            return Ok(vec![refused]);
        }
        let (s, pick) = (c.server, c.pick);
        let method = msg.get("method").and_then(Value::as_str);
        if method == Some("tools/call")
            && let Err(e) = self.gate(c, msg, now)
        {
            let id = msg.get("id").cloned().unwrap_or_default();
            return Ok(vec![error(&id, -32602, &e)]);
        }
        let (url, way, _) = discover::target(s)?;
        let headers = self.headers(s, pick.account.as_deref(), now)?;
        let transport = match way {
            Way::Builtin(b) => {
                return Ok(builtin::answer(b, (&*self.net, &url), (&headers, now), msg)
                    .into_iter()
                    .map(|m| offered(only(m, pick.tools.as_deref()), s))
                    .collect());
            }
            Way::Mcp(t) => t,
        };
        let key = (c.thread.to_owned(), s.name.clone());
        let held = {
            let mut all = lock(&self.sessions);
            all.retain(|_, (_, at)| now.saturating_sub(*at) < IDLE);
            all.get_mut(&key).map(|(s, at)| {
                *at = now;
                Arc::clone(s)
            })
        };
        let session = if let Some(h) = held {
            h
        } else {
            let fresh = Arc::new(Session::open(&*self.net, (&url, transport), &headers)?);
            lock(&self.sessions).insert(key.clone(), (Arc::clone(&fresh), now));
            fresh
        };
        let got = session
            .send(&*self.net, (&headers, self.answer_wait), msg)
            .inspect_err(|_| {
                lock(&self.sessions).remove(&key);
            })?;
        Ok(match method {
            Some("tools/list") => got
                .into_iter()
                .map(|m| offered(only(m, pick.tools.as_deref()), s))
                .collect(),
            _ => got,
        })
    }
}
