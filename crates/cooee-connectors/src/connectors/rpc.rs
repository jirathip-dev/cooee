use serde_json::Value;

use super::{
    Auth, Clock, Connectors, builtin,
    calls::{Decision, Permit, Raise, decide, offered},
    credential::{Sent, changed, needs},
    discover::{self, Way},
    net::Watched,
    sessions::{Bound, Post},
};
use crate::{
    agents::Agent,
    mcp::{Pick, Server, error, only, unbatched},
};

/// One thread's JSON-RPC message to a remote server it was granted: who calls, through which pick, and the server's hooks into the thread (its grant read again, the check of a `tools/call`, and its cards).
pub struct Call<'a> {
    /// The thread.
    pub thread: &'a str,
    /// Its persona.
    pub persona: &'a Agent,
    /// Its persona's pick of the server.
    pub pick: &'a Pick,
    /// The server, on.
    pub server: &'a Server,
    /// Reads the grant again: the persona's pick of the server and the server, as they are now.
    pub granted: &'a dyn Fn() -> Result<(Pick, Server), String>,
    /// Checks a `tools/call` of a tool again: the grant still holds, the pick allows it, no rule denies it.
    pub check: &'a dyn Fn(&str) -> Result<(), String>,
    /// Raises a write call's card.
    pub raise: Raise<'a>,
}

fn tool(msg: &Value) -> &str {
    msg.pointer("/params/name")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn is(msg: &Value, method: &str) -> bool {
    msg.get("method").and_then(Value::as_str) == Some(method)
}

fn denied(msg: &Value, why: String) -> Result<Vec<Value>, String> {
    if !is(msg, "tools/call") {
        return Err(why);
    }
    let id = msg.get("id").cloned().unwrap_or_default();
    Ok(vec![error(&id, -32602, &why)])
}

fn same_grant(c: &Call<'_>) -> Result<Pick, String> {
    let (pick, server) = (c.granted)()?;
    if pick.account == c.pick.account && server == *c.server {
        return Ok(pick);
    }
    Err(changed(&c.server.name))
}

fn listed(c: &Call<'_>, msg: &Value, got: Vec<Value>) -> Result<Vec<Value>, String> {
    if !is(msg, "tools/list") {
        return Ok(got);
    }
    let tools = same_grant(c)?.tools;
    Ok(got
        .into_iter()
        .map(|m| offered(only(m, tools.as_deref()), c.server))
        .collect())
}

impl Connectors {
    fn signed(&self, c: &Call<'_>) -> Result<Option<String>, String> {
        let (_, _, auth) = discover::target(c.server)?;
        match c.pick.account.as_deref() {
            Some(account) if !matches!(auth, Auth::None) => self.sign_in(&c.server.name, account),
            _ => Ok(None),
        }
    }

    fn identity(&self, c: &Call<'_>) -> Result<Option<String>, String> {
        let (_, _, auth) = discover::target(c.server)?;
        let (sign_in, name) = (self.signed(c)?, &c.server.name);
        if sign_in.is_some() || matches!(auth, Auth::None) {
            return Ok(sign_in);
        }
        Err(c.pick.account.as_deref().map_or_else(
            || format!("{name}: the pick names no account"),
            |account| needs(name, account),
        ))
    }

    fn headers(
        &self,
        s: &Server,
        (account, sign_in): (Option<&str>, Option<&str>),
        now: Clock<'_>,
        again: Option<&Sent>,
    ) -> Result<Sent, String> {
        let (_, refs) = s.resolved(&self.data)?;
        let mut sent = Sent {
            headers: refs.iter().map(|(k, v)| format!("{k}: {v}")).collect(),
            expires: u64::MAX,
            sign_in: sign_in.map(str::to_owned),
        };
        if let Some(who) = account.zip(sign_in) {
            let ((k, v), expires) = self.credential(s, who, now, again)?;
            sent.headers.push(format!("{k}: {v}"));
            sent.expires = expires;
        }
        Ok(sent)
    }

    fn gate(
        &self,
        c: &Call<'_>,
        sign_in: Option<&str>,
        msg: &Value,
        now: u64,
    ) -> Result<(), String> {
        let tool = tool(msg);
        let args = msg
            .pointer("/params/arguments")
            .cloned()
            .unwrap_or_default();
        (c.check)(tool).and_then(|()| match decide(c.server, tool) {
            Decision::Allow => Ok(()),
            Decision::Ask => {
                let key = Permit {
                    thread: c.thread.to_owned(),
                    server: c.server.clone(),
                    account: c.pick.account.clone(),
                    sign_in: sign_in.map(str::to_owned),
                    tool: tool.to_owned(),
                    args: args.to_string(),
                };
                self.ask(c.raise, (c.persona, c.pick), &key, now)
            }
            Decision::Deny => Err(format!("tool {tool} isn't offered")),
        })
    }

    /// Forwards thread `c`'s message `msg` to its remote server (or answers it as a built-in): a `tools/call` is checked and, for a write, asked about first (a batch is refused, so none slips past).
    pub fn rpc(&self, c: &Call<'_>, msg: &Value, now: Clock<'_>) -> Result<Vec<Value>, String> {
        if let Some(refused) = unbatched(msg) {
            return Ok(vec![refused]);
        }
        let sign_in = self.identity(c)?;
        let sign_in = sign_in.as_deref();
        if is(msg, "tools/call")
            && let Err(e) = self.gate(c, sign_in, msg, now())
        {
            return denied(msg, e);
        }
        let who = (c.pick.account.as_deref(), sign_in);
        let first = match self.headers(c.server, who, now, None) {
            Err(e) if e == changed(&c.server.name) => return denied(msg, e),
            first => first?,
        };
        let (mut got, status) = self.attempt(c, msg, &first, now);
        let (_, _, auth) = discover::target(c.server)?;
        if status == 401 && matches!(auth, Auth::OAuth { .. }) {
            let renewed = self.headers(c.server, who, now, Some(&first))?;
            (got, _) = self.attempt(c, msg, &renewed, now);
        }
        listed(c, msg, got?)
    }

    fn attempt(
        &self,
        c: &Call<'_>,
        msg: &Value,
        sent: &Sent,
        now: Clock<'_>,
    ) -> (Result<Vec<Value>, String>, u16) {
        let name = c.server.name.as_str();
        let still = || {
            if is(msg, "tools/call") {
                (c.check)(tool(msg))?;
            }
            same_grant(c)?;
            if self.signed(c)? != sent.sign_in {
                return Err(changed(name));
            }
            if sent.expires <= now() {
                return Err(format!(
                    "{name}'s token expired before this call was sent: call it again"
                ));
            }
            Ok(())
        };
        let net = Watched::new(&*self.net, &still);
        let got = self.forward(c, (&net, sent), msg, now());
        match net.refused() {
            Some(why) => (denied(msg, why.clone()), 0),
            None => (got, net.status()),
        }
    }

    fn forward(
        &self,
        c: &Call<'_>,
        (net, sent): (&Watched<'_>, &Sent),
        msg: &Value,
        now: u64,
    ) -> Result<Vec<Value>, String> {
        let s = c.server;
        let (url, way, _) = discover::target(s)?;
        let transport = match way {
            Way::Builtin(b) => {
                return Ok(builtin::answer(b, (net, &url), (&sent.headers, now), msg));
            }
            Way::Mcp(t) => t,
        };
        self.post(&Post {
            key: (c.thread.to_owned(), s.name.clone()),
            to: Bound {
                url,
                transport,
                headers: s.headers.clone(),
                account: c.pick.account.clone(),
                sign_in: sent.sign_in.clone(),
            },
            net,
            how: (&sent.headers, self.answer_wait),
            msg,
            now,
        })
    }
}
