use std::{
    sync::{Arc, Mutex, mpsc},
    time::{Duration, UNIX_EPOCH},
};

use serde_json::Value;

use super::{Class, Connectors, TEN_MINUTES, Target, Tools, lock};
use crate::{
    agents::Agent,
    mcp::{Pick, Server, Source},
};

/// A write call the owner is asked about: the thread, the server, its account and sign-in, the tool and its exact arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permit {
    /// The thread that calls.
    pub thread: String,
    /// The server, as it was when the card was raised.
    pub server: Server,
    /// The account it runs as.
    pub account: Option<String>,
    /// That account's sign-in, when the server needs one.
    pub sign_in: Option<String>,
    /// The tool.
    pub tool: String,
    /// Its arguments, as JSON text.
    pub args: String,
}

pub(super) type Permits = Arc<Mutex<Vec<(Permit, u64)>>>;

/// What a call of a tool does: run, ask the owner first, or not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "each names its decision")]
pub enum Decision {
    Allow,
    Ask,
    Deny,
}

/// What the owner's Allow on a card runs.
pub type Allowed = Box<dyn FnOnce() -> Result<String, String> + Send>;

/// Raises a card in a thread saying what and its detail; its Allow runs the given [`Allowed`].
pub type Raise<'a> = &'a dyn Fn(&str, (String, String), Allowed) -> Result<(), String>;

/// `s`'s tools as read, write and never: a catalogue entry's, a typed URL's reads, else every tool a write.
#[must_use]
pub fn tools(s: &Server) -> Tools {
    match s.source() {
        Ok(Source::Catalogue(e)) => e.tools.clone(),
        Ok(Source::Typed { read, .. }) => Tools {
            read: read.to_vec(),
            ..Tools::default()
        },
        Ok(Source::Command { .. }) | Err(_) => Tools::default(),
    }
}

/// What a call of `tool` on `s` does: a read runs, a write asks (a built-in has none: it is refused), a never is refused.
#[must_use]
pub fn decide(s: &Server, tool: &str) -> Decision {
    let builtin = matches!(s.source(), Ok(Source::Catalogue(e)) if matches!(e.target, Target::Builtin { .. }));
    match tools(s).class(tool) {
        Class::Read => Decision::Allow,
        Class::Write if !builtin => Decision::Ask,
        Class::Write | Class::Never => Decision::Deny,
    }
}

/// `msg`, a `tools/list` answer, without `s`'s never tools.
#[must_use]
pub fn offered(mut msg: Value, s: &Server) -> Value {
    let all = tools(s);
    if let Some(list) = msg
        .pointer_mut("/result/tools")
        .and_then(Value::as_array_mut)
    {
        list.retain(|t| t["name"].as_str().map(|n| all.class(n)) != Some(Class::Never));
    }
    msg
}

fn now_ms() -> u64 {
    let ms = crate::clock::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    u64::try_from(ms).unwrap_or(u64::MAX)
}

impl Connectors {
    fn permitted(&self, key: &Permit, now: u64) -> bool {
        let mut held = lock(&self.permits);
        held.retain(|(_, at)| now.saturating_sub(*at) <= TEN_MINUTES);
        let at = held.iter().position(|(k, _)| k == key);
        at.map(|i| held.swap_remove(i)).is_some()
    }

    /// Asks the owner about write call `key` of `persona`'s `pick` on a card (`raise`), and waits up to ten minutes for their Allow; an Allow given before (and unused) lets it run at once.
    pub fn ask(
        &self,
        raise: Raise<'_>,
        (persona, pick): (&Agent, &Pick),
        key: &Permit,
        now: u64,
    ) -> Result<(), String> {
        self.ask_within(raise, (persona, pick), key, (now, TEN_MINUTES))
    }

    pub(super) fn ask_within(
        &self,
        raise: Raise<'_>,
        (persona, pick): (&Agent, &Pick),
        key: &Permit,
        (now, wait): (u64, u64),
    ) -> Result<(), String> {
        if self.permitted(key, now) {
            return Ok(());
        }
        let account = pick
            .account
            .as_deref()
            .map_or_else(String::new, |a| format!(" ({a})"));
        let what = format!(
            "{} · {}{account}: {} {}",
            persona.name, key.server.name, key.tool, key.args
        );
        let (tx, rx) = mpsc::channel();
        let (permits, k) = (Arc::clone(&self.permits), key.clone());
        let allowed: Allowed = Box::new(move || {
            lock(&permits).push((k, now_ms()));
            tx.send(()).ok();
            Ok("allowed".to_owned())
        });
        raise(&key.thread, (what, key.args.clone()), allowed)?;
        match rx.recv_timeout(Duration::from_millis(wait)) {
            Ok(()) if self.permitted(key, now) => Ok(()),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(format!(
                "{} waits for the owner's answer on its card: call it again with the same arguments once they allow it",
                key.tool
            )),
            _ => Err(format!(
                "the owner didn't allow {}: its card was declined or expired",
                key.tool
            )),
        }
    }
}
