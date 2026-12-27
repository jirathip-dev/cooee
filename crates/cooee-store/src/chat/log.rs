use super::{Body, Item, Reacted, Turn, show::Tries};

#[derive(Debug, Clone, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "a change lives only until it is published; boxing every item for it isn't worth it"
)]
pub enum Change {
    Item(Item),
    Text(String),
    State(Turn),
}

const MOVED_ON: &str = "stale: the agent moved on";

/// A thread's items and its turn in progress.
#[derive(Debug, Clone, Default)]
pub struct Chat {
    /// Every committed item, by id.
    pub items: Vec<Item>,
    /// The turn in progress.
    pub turn: Turn,
    pub(super) start: usize,
    pub(super) tries: Tries,
}

impl Chat {
    /// What an agent is doing between its live events.
    pub const THINKING: &str = "Thinking…";
    pub(crate) const TYPING: &str = "Typing…";

    /// A chat from its stored item versions (oldest first; a later version of an id replaces the earlier).
    #[must_use]
    pub fn from_versions(versions: Vec<Item>) -> Self {
        let mut chat = Self::default();
        for item in versions {
            chat.put(item);
        }
        chat.start = chat.items.len();
        chat
    }

    /// The newest shed event seq the items since the agent last ended reflect.
    #[must_use]
    pub fn seq(&self) -> u64 {
        let ended = self
            .items
            .iter()
            .rposition(|i| matches!(i.body, Body::Ended { .. }));
        let since = ended.map_or(0, |at| at + 1);
        let tail = self.items.get(since..).unwrap_or_default();
        tail.iter().map(|i| i.seq).max().unwrap_or(0)
    }

    fn put(&mut self, item: Item) -> Item {
        match self.items.binary_search_by_key(&item.id, |i| i.id) {
            Ok(at) => {
                if let Some(i) = self.items.get_mut(at) {
                    i.clone_from(&item);
                }
            }
            Err(at) => self.items.insert(at, item.clone()),
        }
        item
    }

    /// Adds a new item with the next id.
    pub fn push(&mut self, at: u64, seq: u64, body: Body) -> Item {
        self.said(at, seq, String::new(), body)
    }

    /// [`Chat::push`] by `speaker` (a room's).
    pub fn said(&mut self, at: u64, seq: u64, speaker: String, body: Body) -> Item {
        let id = self.items.last().map_or(1, |i| i.id + 1);
        self.put(Item {
            id,
            at,
            seq,
            speaker,
            body,
            reactions: Vec::new(),
        })
    }

    /// `by` adds (`on`) or takes back its `emoji` on item `id`; `None` when there is no such item or nothing changed.
    pub fn react(&mut self, id: u64, by: &str, emoji: &str, on: bool) -> Option<Item> {
        let at = self.items.binary_search_by_key(&id, |i| i.id).ok()?;
        let item = self.items.get_mut(at)?;
        let mine = |r: &Reacted| r.by == by && r.emoji == emoji;
        let had = item.reactions.iter().any(mine);
        if had == on {
            return None;
        }
        if on {
            item.reactions.push(Reacted {
                by: by.to_owned(),
                emoji: emoji.to_owned(),
            });
        } else {
            item.reactions.retain(|r| !mine(r));
        }
        Some(item.clone())
    }

    /// Replaces item `id`'s body; `None` when there is no such item.
    pub fn update(&mut self, id: u64, seq: u64, f: impl FnOnce(&mut Body)) -> Option<Item> {
        let at = self.items.binary_search_by_key(&id, |i| i.id).ok()?;
        let item = self.items.get_mut(at)?;
        f(&mut item.body);
        item.seq = item.seq.max(seq);
        Some(item.clone())
    }

    pub(super) fn find(&self, f: impl Fn(&Body) -> bool) -> Option<u64> {
        self.items
            .get(self.start..)
            .unwrap_or_default()
            .iter()
            .rev()
            .find(|i| f(&i.body))
            .map(|i| i.id)
    }

    fn lane<'a>(&self, state: &'a str) -> &'a str {
        let turns = |b: &&Body| {
            matches!(
                b,
                Body::You { .. }
                    | Body::Agent { .. }
                    | Body::Tool { .. }
                    | Body::Plan { .. }
                    | Body::Approval { .. }
            )
        };
        let last = self.items.iter().rev().map(|i| &i.body).find(turns);
        if state == "running" && matches!(last, Some(Body::Agent { .. })) {
            "done"
        } else {
            state
        }
    }

    pub(super) fn state(&mut self, state: &str, note: Option<String>) -> Change {
        self.turn.report(self.lane(state), note);
        Change::State(self.turn.clone())
    }

    pub(super) fn end(&mut self, at: u64, seq: u64, status: Option<&str>) -> Vec<Change> {
        self.turn.text.clear();
        self.turn.doing = None;
        let plain = self.unasked(at);
        let open: Vec<u64> = self
            .items
            .get(self.start..)
            .unwrap_or_default()
            .iter()
            .filter(|i| matches!(&i.body, Body::Tool { ended: None, .. }))
            .map(|i| i.id)
            .collect();
        let changes = open
            .into_iter()
            .filter_map(|id| {
                self.update(id, seq, |b| {
                    if let Body::Tool {
                        status: s, ended, ..
                    } = b
                    {
                        if let Some(status) = status {
                            status.clone_into(s);
                        }
                        *ended = Some(at);
                    }
                })
            })
            .map(Change::Item)
            .chain(plain)
            .collect::<Vec<_>>();
        self.start = self.items.len();
        self.moved_on(seq).into_iter().chain(changes).collect()
    }

    /// Takes the state shed says the agent is in, and closes its questions when its turn is over.
    pub fn reported(&mut self, state: &str, note: Option<String>) -> Vec<Change> {
        let state = self.lane(state);
        self.turn.report(state, note);
        if matches!(state, "done" | "error") {
            self.moved_on(0)
        } else {
            Vec::new()
        }
    }

    /// Ends at `at` a turn whose reply never comes: what it was saying is dropped, so the next reply starts empty.
    pub fn unsaid(&mut self, at: u64) -> Vec<Change> {
        if self.turn.text.is_empty() && self.turn.doing.is_none() {
            return Vec::new();
        }
        let mut changes = self.end(at, 0, Some("cancelled"));
        changes.push(Change::State(self.turn.clone()));
        changes
    }

    /// Closes every question of the agent that still waits: its turn is over, so no answer reaches it.
    pub fn moved_on(&mut self, seq: u64) -> Vec<Change> {
        let theirs = |i: &&Item| match &i.body {
            Body::Approval { card, .. } => card.form.is_none(),
            Body::Unknown(u) => u.by_agent(),
            _ => false,
        };
        let open = self.items.iter().filter(|i| i.open());
        let open: Vec<u64> = open.filter(theirs).map(|i| i.id).collect();
        let closed = open.into_iter().filter_map(|id| {
            self.update(id, seq, |b| match b {
                Body::Approval { card, .. } => card.line = Some(MOVED_ON.to_owned()),
                Body::Unknown(u) => u.close(MOVED_ON),
                _ => {}
            })
        });
        closed.map(Change::Item).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r6_folding_a_long_log_is_within_budget() {
        let versions: Vec<Item> = (0..30)
            .flat_map(|v| {
                (1..=1000).map(move |id| Item {
                    id,
                    at: id,
                    seq: v * 1000 + id,
                    speaker: String::new(),
                    reactions: Vec::new(),
                    body: Body::Agent {
                        text: format!("reply {id} v{v}"),
                        stop_reason: "end_turn".to_owned(),
                    },
                })
            })
            .collect();
        let at = crate::clock::instant();
        let chat = Chat::from_versions(versions);
        let took = at.elapsed();
        assert_eq!((chat.items.len(), chat.seq()), (1000, 30_000));
        if option_env!("GATEKEEPER_HOST") == Some("ci") {
            assert!(took < std::time::Duration::from_millis(300), "{took:?}");
        } else {
            crate::note!("1000 items from 30 versions: {took:?}");
        }
    }

    #[test]
    fn a_repeated_id_is_one_row() {
        let you = |text: &str| Item {
            id: 7,
            at: 1,
            seq: 0,
            speaker: String::new(),
            reactions: Vec::new(),
            body: Body::You {
                text: text.to_owned(),
                random_id: "r".to_owned(),
                files: Vec::new(),
                routine: None,
                via: None,
                aside: false,
            },
        };
        let chat = Chat::from_versions((0..5).map(|i| you(&format!("v{i}"))).collect());
        assert_eq!(chat.items, [you("v4")]);
    }

    #[test]
    fn a_tool_call_keeps_the_turn_going_and_a_program_left_behind_does_not() {
        let mut chat = Chat::default();
        let mut lane = |s: &str| {
            chat.reported(s, None);
            chat.turn.state.clone()
        };
        let shown = ["running", "waiting-approval", "rate-limited", "hibernated"].map(&mut lane);
        assert_eq!(shown, ["working", "blocked", "limited", "done"]);
        let reply = Body::Agent {
            text: "the server is up".to_owned(),
            stop_reason: "end_turn".to_owned(),
        };
        chat.push(1, 1, reply);
        let text = "now on another model".to_owned();
        chat.push(2, 2, Body::Note { text });
        chat.reported("running", None);
        assert_eq!(chat.turn.state, "done");
    }

    #[test]
    fn a_turn_that_ends_closes_the_agents_newer_question_and_leaves_cooees_own() {
        let ask = |id: u64, form: Option<&str>| -> Item {
            serde_json::from_value(serde_json::json!({ "id": id, "at": id, "kind": "approval",
                "tool": "Scan", "options": [], "form": form, "waits": true,
                "card": { "kind": "retina", "waits": true, "eye": "left" } }))
            .unwrap()
        };
        let mut chat = Chat::from_versions(vec![ask(1, None), ask(2, Some("retina"))]);
        assert!(chat.items.iter().all(Item::open));
        let closed = chat.reported("done", None);
        assert_eq!(closed, [Change::Item(chat.items[0].clone())]);
        assert!(!chat.items[0].open() && chat.items[0].closed());
        assert!(chat.items[1].open() && !chat.items[1].closed());
        let sent = serde_json::to_value(&chat.items[0]).unwrap();
        assert_eq!(
            (&sent["line"], &sent["waits"]),
            (&MOVED_ON.into(), &false.into())
        );
        assert_eq!(sent["card"]["eye"], "left");
        assert_eq!(chat.reported("done", None), []);
    }
}
