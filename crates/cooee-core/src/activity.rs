//! The Live Activity and the widgets' glance (#3): the one activity ranked asks › failed › running, when its push is
//! due and what it says, and each device's activity tokens; the APNs send is the server's.

#[cfg(test)]
mod tests;
mod tokens;

use serde::{Deserialize, Serialize};

use crate::{Summary, shed_proto::ApprovalOption};

pub use tokens::{ActivityToken, Tokens, aps};

/// What a Live Activity push does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Start,
    Update,
    End,
}

/// The one Live Activity's state: the top thread, ranked asks › failed › running, and the rest as `+N`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    /// `ask`, `failed`, `running` or `ended`.
    pub kind: String,
    /// The thread it opens.
    pub thread: String,
    /// The thread's title.
    pub title: String,
    /// Its persona's id (empty: none).
    pub persona: String,
    /// Its persona's name (else its agent).
    pub name: String,
    /// The question, the failure or the last line.
    pub line: String,
    /// Since when it is in this state, in Unix milliseconds.
    pub since: u64,
    /// The rest: `+2 running` (empty: none).
    pub more: String,
    /// The tools its turn ran so far.
    pub tools: usize,
}

/// Each row's kind for the Live Activity: `ask`, `failed`, `running` (or none).
#[must_use]
pub fn kind(row: &Summary) -> Option<&'static str> {
    match row.state.as_str() {
        "blocked" => Some("ask"),
        "error" => Some("failed"),
        "working" => Some("running"),
        _ => None,
    }
}

/// The one activity over `rows`: the first ask, else failed, else running; `since` says when each thread was first seen in its kind.
#[must_use]
pub fn rank(rows: &[Summary], since: impl Fn(&str) -> u64) -> Option<Shown> {
    let order = ["ask", "failed", "running"];
    let mut ranked: Vec<(usize, &Summary)> = rows
        .iter()
        .filter(|r| !r.archived)
        .filter_map(|r| Some((order.iter().position(|k| Some(*k) == kind(r))?, r)))
        .collect();
    ranked.sort_by_key(|(at, _)| *at);
    let mut ranked = ranked.into_iter();
    let (at, top) = ranked.next()?;
    let mut rest = [0; 3];
    for (i, _) in ranked {
        if let Some(n) = rest.get_mut(i) {
            *n += 1;
        }
    }
    let words = ["ask", "failed", "running"].map(|w| (w, if w == "ask" { "asks" } else { w }));
    let more = rest.iter().zip(words).filter(|(n, _)| **n > 0);
    let more = more.map(|(n, (one, many))| format!("+{n} {}", if *n == 1 { one } else { many }));
    Some(Shown {
        kind: order.get(at).copied().unwrap_or("running").to_owned(),
        thread: top.id.clone(),
        title: top.title.clone(),
        persona: top.persona.clone(),
        name: who(top),
        line: top.last.clone(),
        since: since(&top.id),
        more: more.collect::<Vec<_>>().join(" · "),
        tools: 0,
    })
}

fn who(row: &Summary) -> String {
    if row.persona_name.is_empty() {
        row.agent.clone()
    } else {
        row.persona_name.clone()
    }
}

/// The push due when the activity goes from `sent` (shown at `at`) to `next` at `now` (milliseconds): a start, a state change, an ask or an end at once; a new last line at most once per 15 s.
#[must_use]
pub fn due(sent: Option<&(Shown, u64)>, next: Option<&Shown>, now: u64) -> Option<Event> {
    match (sent, next) {
        (None, None) => None,
        (None, Some(_)) => Some(Event::Start),
        (Some(_), None) => Some(Event::End),
        (Some((was, _)), Some(n))
            if (&was.kind, &was.thread, &was.more) != (&n.kind, &n.thread, &n.more) =>
        {
            Some(Event::Update)
        }
        (Some((was, at)), Some(n)) => {
            (was.line != n.line && now >= at.saturating_add(15_000)).then_some(Event::Update)
        }
    }
}

/// One row of the glance: a thread that needs you or runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Glanced {
    /// The thread it opens.
    pub thread: String,
    /// Its title.
    pub title: String,
    /// Its persona's id (empty: none).
    pub persona: String,
    /// Its persona's name (else its agent).
    pub name: String,
    /// The question or the last line.
    pub line: String,
    /// Since when it is in this state, in Unix milliseconds.
    pub since: u64,
    /// An ask's open approval card, answered by its item id (none: no card waits).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<Pending>,
    /// A running turn's tools so far (none: not counted).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<usize>,
}

/// An open approval card: its item, what it asks and the options it offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    /// The card's item id: an answer names it, so it never lands on a later card.
    pub item: u64,
    /// What it asks for.
    pub tool: String,
    /// Its own options, as the card shows them.
    pub options: Vec<ApprovalOption>,
}

/// What the widgets show (`GET /glance`): the asks and what runs, as of `at`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overview {
    /// When it was read, in Unix milliseconds.
    pub at: u64,
    /// The threads that ask you.
    pub asks: Vec<Glanced>,
    /// Reserved (always empty).
    pub blocked: Vec<Glanced>,
    /// The turns that run.
    pub running: Vec<Glanced>,
}

/// The glance over `rows` at `at`; `since` says when each thread was first seen in its state.
#[must_use]
pub fn overview(rows: &[Summary], since: impl Fn(&str) -> u64, at: u64) -> Overview {
    let row = |r: &Summary| Glanced {
        thread: r.id.clone(),
        title: r.title.clone(),
        persona: r.persona.clone(),
        name: who(r),
        line: r.last.clone(),
        since: since(&r.id),
        request: None,
        tools: None,
    };
    let pick = |f: &dyn Fn(&Summary) -> bool| {
        rows.iter()
            .filter(|r| !r.archived && f(r))
            .map(row)
            .collect()
    };
    Overview {
        at,
        asks: pick(&|r| kind(r) == Some("ask")),
        blocked: Vec::new(),
        running: pick(&|r| r.state == "working"),
    }
}
