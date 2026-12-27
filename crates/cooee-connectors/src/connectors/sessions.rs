use std::sync::Arc;

use serde_json::Value;

use super::{
    Connectors, HttpsUrl, IDLE, Transport, lock,
    net::Watched,
    upstream::{How, Session, greets, starts},
};
use crate::mcp::Refs;

pub(super) type Key = (String, String);

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Bound {
    pub(super) url: HttpsUrl,
    pub(super) transport: Transport,
    pub(super) headers: Refs,
    pub(super) account: Option<String>,
    pub(super) sign_in: Option<String>,
}

#[derive(Default)]
pub(super) struct Held {
    live: Option<(Bound, Arc<Session>)>,
    hello: Option<Value>,
    at: u64,
}

pub(super) struct Post<'a> {
    pub(super) key: Key,
    pub(super) to: Bound,
    pub(super) net: &'a Watched<'a>,
    pub(super) how: How<'a>,
    pub(super) msg: &'a Value,
    pub(super) now: u64,
}

impl Connectors {
    fn session(&self, p: &Post<'_>) -> Result<Arc<Session>, String> {
        let hello = {
            let mut all = lock(&self.sessions);
            all.retain(|_, h| {
                let used = p.now.saturating_sub(h.at) < IDLE;
                h.live.take_if(|_| !used);
                used || h.hello.is_some()
            });
            let held = all.entry(p.key.clone()).or_default();
            held.at = p.now;
            if starts(p.msg) {
                held.hello = Some(p.msg.clone());
            }
            match &held.live {
                Some((to, s)) if *to == p.to => return Ok(Arc::clone(s)),
                _ => held.live = None,
            }
            held.hello.clone()
        };
        let fresh = Session::open(p.net, (&p.to.url, p.to.transport), p.how.0)?;
        if let Some(hello) = hello {
            fresh.greet(hello, p.net, p.how, p.msg)?;
        }
        let fresh = Arc::new(fresh);
        let mut all = lock(&self.sessions);
        let held = all.entry(p.key.clone()).or_default();
        held.live = Some((p.to.clone(), Arc::clone(&fresh)));
        held.at = held.at.max(p.now);
        Ok(fresh)
    }

    fn end_session(&self, key: &Key, gone: &Arc<Session>) -> bool {
        lock(&self.sessions).get_mut(key).is_some_and(|held| {
            held.live.take_if(|(_, s)| Arc::ptr_eq(s, gone));
            held.hello.is_some()
        })
    }

    pub(super) fn post(&self, p: &Post<'_>) -> Result<Vec<Value>, String> {
        let mut session = self.session(p)?;
        let mut got = session.send(p.net, p.how, p.msg);
        if got.as_ref().is_ok_and(|a| a.lost) && self.end_session(&p.key, &session) {
            session = self.session(p)?;
            got = session.send(p.net, p.how, p.msg);
        }
        let ends = match &got {
            Ok(a) => {
                let unwelcome = greets(p.msg) && a.welcomes(p.msg).is_err();
                a.lost || unwelcome || (session.streams() && a.status == 401)
            }
            Err(_) => greets(p.msg) || p.net.refused().is_none(),
        };
        if ends {
            self.end_session(&p.key, &session);
        }
        got.map(|a| a.into_messages(p.msg))
    }
}
