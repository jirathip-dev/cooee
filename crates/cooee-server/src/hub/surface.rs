use std::{collections::HashMap, sync::Mutex};

use cooee_core::{Body, Summary};

use super::{Hub, lock, now};
use crate::push::{Overview, Pending, Shown, due, kind, overview, rank};

const ISLAND_LEASE: u64 = 20_000;

#[derive(Default)]
pub(super) struct Surface {
    since: HashMap<String, (String, u64)>,
    sent: Option<(Shown, u64)>,
    island: u64,
}

#[derive(Default)]
pub(super) struct State {
    surface: Mutex<Surface>,
}

impl Surface {
    fn seen(&mut self, rows: &[Summary], at: u64) {
        self.since
            .retain(|id, (state, _)| rows.iter().any(|r| &r.id == id && &r.state == state));
        for r in rows {
            self.since
                .entry(r.id.clone())
                .or_insert_with(|| (r.state.clone(), at));
        }
    }

    fn since(&self, at: u64) -> impl Fn(&str) -> u64 {
        let since: HashMap<String, u64> = self
            .since
            .iter()
            .map(|(id, (_, t))| (id.clone(), *t))
            .collect();
        move |id| since.get(id).copied().unwrap_or(at)
    }

    fn island(&mut self, on: bool, at: u64) {
        self.island = if on {
            at.saturating_add(ISLAND_LEASE)
        } else {
            0
        };
    }

    fn next(&mut self, rows: &[Summary], at: u64) -> Option<Shown> {
        self.seen(rows, at);
        rank(rows, self.since(at)).filter(|_| at >= self.island)
    }
}

impl Hub {
    /// What needs you and what runs, now (`GET /glance`).
    #[must_use]
    pub fn overview(&self) -> Overview {
        let (rows, at) = (self.list(), now());
        let mut s = lock(&self.areas.surface.surface);
        s.seen(&rows, at);
        let mut shown = overview(&rows, s.since(at), at);
        drop(s);
        for ask in &mut shown.asks {
            ask.request = self.pending(&ask.thread);
        }
        for run in &mut shown.running {
            run.tools = Some(self.tools(&run.thread));
        }
        shown
    }

    /// The Mac island is up (`on`, renewed while it shows) or gone: while it is up the Live Activity ends, so one turn is never on both.
    #[must_use]
    pub fn island(&self, on: bool) -> Overview {
        lock(&self.areas.surface.surface).island(on, now());
        self.overview()
    }

    fn pending(&self, id: &str) -> Option<Pending> {
        let live = self.live(id).ok()?;
        let live = lock(&live);
        live.chat.items.iter().find_map(|i| match &i.body {
            Body::Approval {
                tool,
                options,
                tapped: None,
                chosen: None,
                ..
            } => Some(Pending {
                item: i.id,
                tool: tool.clone(),
                options: options.clone(),
            }),
            _ => None,
        })
    }

    pub(super) fn tools(&self, id: &str) -> usize {
        let Ok(live) = self.live(id) else { return 0 };
        let live = lock(&live);
        let turn = live
            .chat
            .items
            .iter()
            .rev()
            .take_while(|i| !matches!(i.body, Body::You { .. }));
        turn.filter(|i| matches!(i.body, Body::Tool { .. })).count()
    }

    pub(super) fn surface(&self, at: u64) {
        let rows = self.list();
        let mut s = lock(&self.areas.surface.surface);
        let mut next = s.next(&rows, at);
        if let Some(n) = next.as_mut() {
            n.tools = self.tools(&n.thread);
        }
        let Some(event) = due(s.sent.as_ref(), next.as_ref(), at) else {
            return;
        };
        let ended = || {
            let (was, _) = s.sent.clone().unwrap_or_default();
            let replied = rows
                .iter()
                .find(|r| r.id == was.thread && kind(r).is_none());
            Shown {
                kind: "ended".to_owned(),
                line: replied.map_or(was.line.clone(), |r| r.last.clone()),
                more: String::new(),
                since: at,
                ..was
            }
        };
        let shown = next.clone().unwrap_or_else(ended);
        s.sent = next.map(|n| (n, at));
        drop(s);
        match self.push.send_activity(event, &shown) {
            Ok(log) => log.iter().for_each(|l| cooee_core::note!("cooee: push{l}")),
            Err(e) => cooee_core::note!("cooee: push: live activity: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use cooee_core::shed_proto::{EventKind, Reported};
    use serde_json::json;

    use super::super::tests::{event, hub, scratch, seed};
    use super::*;
    use crate::push::Event;

    fn row(id: &str, state: &str) -> Summary {
        Summary {
            id: id.to_owned(),
            state: state.to_owned(),
            ..Summary::default()
        }
    }

    #[test]
    fn a_thread_keeps_the_time_it_entered_its_state_until_the_state_changes() {
        let mut s = Surface::default();
        s.seen(&[row("a", "working")], 10);
        s.seen(&[row("a", "working"), row("b", "working")], 20);
        assert_eq!(
            (s.since(30)("a"), s.since(30)("b"), s.since(30)("c")),
            (10, 20, 30)
        );
        s.seen(&[row("a", "blocked")], 40);
        assert_eq!((s.since(50)("a"), s.since(50)("b")), (40, 50));
    }

    #[test]
    fn the_live_activity_ends_while_the_mac_island_is_up_and_starts_when_it_goes() {
        let mut s = Surface::default();
        let rows = [row("a", "working")];
        let first = s.next(&rows, 1_000);
        assert_eq!(due(None, first.as_ref(), 1_000), Some(Event::Start));
        let sent = first.map(|n| (n, 1_000));
        s.island(true, 2_000);
        let unlocked = s.next(&rows, 2_000);
        assert_eq!(unlocked, None);
        assert_eq!(
            due(sent.as_ref(), unlocked.as_ref(), 2_000),
            Some(Event::End)
        );
        assert_eq!(s.next(&rows, 2_000 + ISLAND_LEASE - 1), None);
        s.island(false, 3_000);
        let locked = s.next(&rows, 3_000);
        assert_eq!(due(None, locked.as_ref(), 3_000), Some(Event::Start));
        s.island(true, 4_000);
        assert_eq!(
            s.next(&rows, 4_000 + ISLAND_LEASE),
            locked,
            "a lapsed lease hands it back"
        );
    }

    #[test]
    fn the_glance_shows_a_working_thread_as_running_then_its_ask() {
        let dir = scratch("glance");
        seed(&dir, "run", "");
        let hub = hub(&dir);
        let report = |seq, state: &str| {
            let r = Reported {
                state: state.to_owned(),
                ..Reported::default()
            };
            hub.apply(event("run", seq, EventKind::State(Box::new(r))));
        };
        report(1, "working");
        let first = hub.overview();
        let running: Vec<&str> = first.running.iter().map(|r| r.thread.as_str()).collect();
        assert_eq!((running, first.asks.len()), (vec!["run"], 0));
        assert!(first.running[0].since <= first.at && first.at <= now());
        report(2, "blocked");
        let asked = hub.overview();
        assert_eq!(
            (asked.running.len(), asked.asks[0].thread.as_str()),
            (0, "run")
        );
    }

    #[test]
    fn the_activity_counts_the_tools_of_the_current_turn_only() {
        let dir = scratch("tools");
        let lines = [
            json!({ "id": 1, "at": 1, "seq": 1, "kind": "you", "text": "go", "random_id": "r1" }),
            json!({ "id": 2, "at": 2, "seq": 2, "kind": "tool", "call": "a", "title": "ls", "status": "completed" }),
            json!({ "id": 3, "at": 3, "seq": 3, "kind": "you", "text": "more", "random_id": "r2" }),
            json!({ "id": 4, "at": 4, "seq": 4, "kind": "tool", "call": "b", "title": "ls", "status": "completed" }),
            json!({ "id": 5, "at": 5, "seq": 5, "kind": "tool", "call": "c", "title": "cat", "status": "completed" }),
        ];
        seed(&dir, "t", &lines.map(|l| l.to_string() + "\n").concat());
        let hub = hub(&dir);
        assert_eq!((hub.tools("t"), hub.tools("gone")), (2, 0));
    }

    #[test]
    fn the_island_reads_an_asks_open_card_and_a_tap_on_its_answered_card_never_answers_it() {
        let dir = scratch("island");
        let option = |id: &str| json!({ "id": id, "name": id, "kind": "allow_once" });
        let lines = [
            json!({ "id": 4, "at": 4, "seq": 4, "kind": "approval", "tool": "Edit a.rs", "options": [option("allow")], "tapped": "allow" }),
            json!({ "id": 7, "at": 7, "seq": 7, "kind": "approval", "tool": "Fetch sec.gov", "options": [option("allow"), option("deny")] }),
        ];
        let lines: Vec<String> = lines.iter().map(ToString::to_string).collect();
        seed(&dir, "ask", &(lines.join("\n") + "\n"));
        let hub = hub(&dir);
        let r = Reported {
            state: "blocked".to_owned(),
            ..Reported::default()
        };
        hub.apply(event("ask", 8, EventKind::State(Box::new(r))));
        let open = |hub: &crate::Hub| hub.island(true).asks[0].request.clone().unwrap();
        let shown = open(&hub);
        let ids: Vec<&str> = shown.options.iter().map(|o| o.id.as_str()).collect();
        assert_eq!(
            (shown.item, shown.tool.as_str(), ids),
            (7, "Fetch sec.gov", vec!["allow", "deny"])
        );
        hub.approve("ask", 4, "deny", None, "mac").unwrap();
        assert_eq!(
            open(&hub).item,
            7,
            "a tap on the answered card reached the open one"
        );
        assert_eq!(
            hub.island(false).asks[0].request.as_ref().map(|p| p.item),
            Some(7)
        );
    }

    #[test]
    fn the_island_counts_each_running_turns_tools() {
        let dir = scratch("island-tools");
        let lines = [
            json!({ "id": 1, "at": 1, "seq": 1, "kind": "you", "text": "go", "random_id": "r1" }),
            json!({ "id": 2, "at": 2, "seq": 2, "kind": "tool", "call": "a", "title": "ls", "status": "completed" }),
            json!({ "id": 3, "at": 3, "seq": 3, "kind": "tool", "call": "b", "title": "cat", "status": "completed" }),
        ];
        seed(&dir, "run", &lines.map(|l| l.to_string() + "\n").concat());
        let hub = hub(&dir);
        let r = Reported {
            state: "working".to_owned(),
            ..Reported::default()
        };
        hub.apply(event("run", 4, EventKind::State(Box::new(r))));
        assert_eq!(hub.island(true).running[0].tools, Some(2));
    }
}
