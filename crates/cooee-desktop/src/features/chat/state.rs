mod rows;

pub use rows::{Mark, Row, ToolStatus};

use cooee_birds::BirdLook;
use cooee_ffi::StreamEvent;
use cooee_ffi::models::QueuedMessage;
#[cfg(any(target_os = "macos", test))]
use cooee_proto::SentFile;
use cooee_proto::api::{Pending, RoomAsk, Slice, codec};
use cooee_proto::{BirdMood, Body, Clock, Item, RoomTurn, Turn};

use crate::shared::lane::Lane;

/// What an event asks of the window besides a redraw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    None,
    Reload,
    Home,
}

/// A chat's state.
#[derive(Debug, Clone, PartialEq)]
pub struct Chat {
    pub thread: String,
    pub title: String,
    /// The persona's (or the thread's) name, over the header bird.
    pub name: String,
    pub bird: BirdLook,
    pub cursor: String,
    items: Vec<Item>,
    skipped_before: usize,
    pending: Option<Pending>,
    waiting: Option<Item>,
    room_asks: Vec<RoomAsk>,
    /// Whose turn it is in a group, and what it does.
    pub taking: Option<RoomTurn>,
    turn: Turn,
    queue: Vec<QueuedMessage>,
    unsent: Vec<(String, String)>,
    #[cfg(any(target_os = "macos", test))]
    read_sent: u64,
    #[cfg(any(target_os = "macos", test))]
    read_confirmed: u64,
}

impl Chat {
    /// The chat `thread` as `slice` holds it.
    #[must_use]
    pub fn new(thread: &str, (title, name): (&str, &str), bird: BirdLook, slice: Slice) -> Self {
        let pending = slice.pending.filter(|p| {
            !slice.items.iter().any(
                |i| matches!(&i.body, Body::You { random_id, .. } if random_id == &p.random_id),
            )
        });
        let waiting = slice
            .waiting
            .filter(|w| !slice.items.iter().any(|i| i.id == w.id));
        Self {
            thread: thread.to_owned(),
            title: title.to_owned(),
            name: name.to_owned(),
            bird,
            cursor: slice.cursor,
            items: slice.items,
            skipped_before: slice.skipped_before,
            pending,
            waiting,
            room_asks: slice.asks,
            taking: slice.taking,
            turn: slice.turn,
            queue: slice.queue.into_iter().map(Into::into).collect(),
            unsent: Vec::new(),
            #[cfg(any(target_os = "macos", test))]
            read_sent: 0,
            #[cfg(any(target_os = "macos", test))]
            read_confirmed: 0,
        }
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn newest_file(&self, like: &SentFile) -> Option<SentFile> {
        self.items.iter().rev().find_map(|i| match &i.body {
            Body::File(f) if f.title == like.title && f.kind() == like.kind() => Some(f.clone()),
            _ => None,
        })
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn card(&self, item: u64) -> Option<&cooee_proto::ChatCard> {
        let at = self.items.binary_search_by_key(&item, |i| i.id).ok()?;
        match &self.items.get(at)?.body {
            Body::Card(reply) => Some(&reply.card),
            _ => None,
        }
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn has(&self, sent: &str) -> bool {
        let said = |i: &Item| matches!(&i.body, Body::You { random_id, .. } if random_id == sent);
        self.items.iter().any(said)
            || self.queue.iter().any(|q| q.random_id == sent)
            || self.pending.as_ref().is_some_and(|p| p.random_id == sent)
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn waits_on(&self, at: (&str, u64), clock: Clock) -> bool {
        self.rows(clock).iter().any(|row| {
            let Row::Card { thread, item, card } = row else {
                return false;
            };
            let asked = card.ask().map_or(*item, |ask| ask.item);
            thread == at.0 && (*item == at.1 || asked == at.1)
        })
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn last_reply(&self) -> Option<u64> {
        self.items.iter().rev().find_map(|item| match &item.body {
            Body::Agent { text, stop_reason } if !text.is_empty() && stop_reason != "cancelled" => {
                Some(item.id)
            }
            _ => None,
        })
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn running_step(&self) -> Option<String> {
        for item in self.items.iter().rev() {
            match &item.body {
                Body::You { .. } => break,
                Body::Tool {
                    status, subject, ..
                } if ToolStatus::of(status) == ToolStatus::Running => {
                    return Some(if subject.trim().is_empty() {
                        "Working…".to_owned()
                    } else {
                        subject.clone()
                    });
                }
                _ => {}
            }
        }
        None
    }

    #[must_use]
    pub(crate) fn lane(&self) -> Lane {
        Lane::of(&self.turn.state)
    }

    #[cfg(any(target_os = "macos", test))]
    #[must_use]
    pub(crate) fn queues(&self) -> bool {
        self.lane() == Lane::Working
    }

    /// How many older items exist before the earliest loaded item.
    #[must_use]
    pub const fn skipped_before(&self) -> usize {
        self.skipped_before
    }

    #[cfg(any(target_os = "macos", test))]
    #[must_use]
    pub(crate) fn has_older(&self) -> bool {
        self.skipped_before > 0 && self.oldest_id().is_some()
    }

    #[cfg(any(target_os = "macos", test))]
    #[must_use]
    pub(crate) fn oldest_id(&self) -> Option<u64> {
        self.items.first().map(|i| i.id)
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn prepend_older(&mut self, slice: Slice) {
        self.skipped_before = slice.skipped_before;
        for item in slice.items {
            if let Err(at) = self.items.binary_search_by_key(&item.id, |i| i.id) {
                self.items.insert(at, item);
            }
        }
        if let Some(waiting) = &self.waiting
            && self.items.iter().any(|i| i.id == waiting.id)
        {
            self.waiting = None;
        }
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn take_read_mark(&mut self) -> Option<u64> {
        let last = self.items.last()?.id;
        if last > self.read_sent {
            self.read_sent = last;
            Some(last)
        } else {
            None
        }
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn confirm_read_mark(&mut self, item: u64) {
        self.read_confirmed = self.read_confirmed.max(item);
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn retry_read_mark(&mut self) {
        self.read_sent = self.read_confirmed;
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn newest(&self) -> Option<u64> {
        self.items.last().map(|i| i.id)
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn refresh(&mut self, slice: Slice) {
        let names = (self.title.as_str(), self.name.as_str());
        let fresh = Self::new(&self.thread, names, self.bird, slice);
        let old = std::mem::replace(self, fresh);
        self.read_sent = old.read_sent;
        self.read_confirmed = old.read_confirmed;
        let sending = old.unsent.into_iter();
        self.unsent = sending.filter(|(id, _)| !self.has(id)).collect();
        let ends = old.items.last().map(|i| i.id).zip(self.oldest_id());
        if let Some((_, first)) = ends.filter(|(last, first)| last >= first) {
            self.skipped_before = old.skipped_before;
            let older = old.items.into_iter().take_while(|i| i.id < first);
            self.items.splice(0..0, older);
        }
    }

    /// How the header bird acts: speaking while the reply streams, working while a tool runs, thinking otherwise while the turn works, asking while it needs you.
    #[must_use]
    pub fn mood(&self) -> BirdMood {
        if self.lane() != Lane::Working {
            if self.waiting.as_ref().is_some_and(Item::waits)
                || self.room_asks.iter().any(|a| a.item.waits())
            {
                return BirdMood::NeedsYou;
            }
            return self.lane().mood();
        }
        let tool_running = self.items.last().is_some_and(|i| {
            matches!(&i.body, Body::Tool { status, .. } if ToolStatus::of(status) == ToolStatus::Running)
        });
        match (self.turn.text.is_empty(), tool_running) {
            (false, _) => BirdMood::Speaking,
            (true, true) => BirdMood::Working,
            (true, false) => BirdMood::Thinking,
        }
    }

    /// Keeps `text` (sent with `random_id`) as an unsent bubble until its item arrives.
    pub fn sending(&mut self, random_id: &str, text: &str) {
        self.unsent.push((random_id.to_owned(), text.to_owned()));
    }

    /// The send keyed `random_id` failed or was queued: its bubble goes.
    pub fn sent(&mut self, random_id: &str) {
        self.unsent.retain(|(id, _)| id != random_id);
    }

    /// Folds in one stream event.
    pub fn apply(&mut self, event: StreamEvent) -> Effect {
        match event {
            StreamEvent::Item { item } => {
                if let Ok(item) = codec::decode::<Item>(item.encoded.as_bytes()) {
                    self.upsert(item);
                }
            }
            StreamEvent::RoomAsk { ask } => {
                if let Ok(item) = codec::decode::<Item>(ask.item.encoded.as_bytes()) {
                    self.upsert_room_ask(RoomAsk {
                        member: ask.member,
                        session: ask.session,
                        item,
                    });
                }
            }
            StreamEvent::Text { text } => self.turn.text.push_str(&text),
            StreamEvent::State { turn } => {
                self.turn = Turn {
                    text: turn.text,
                    state: turn.state,
                    note: turn.note,
                    ..Turn::default()
                };
            }
            StreamEvent::Queue { queued } => self.queue = queued,
            StreamEvent::Reset => return Effect::Reload,
            StreamEvent::Changed => return Effect::Home,
            StreamEvent::Alert { .. } | StreamEvent::AlertOver { .. } => {}
            StreamEvent::RoomTurn { turn } => self.taking = Some(turn),
            StreamEvent::RoomStop { .. } => {
                self.taking = None;
                self.room_asks.clear();
            }
        }
        Effect::None
    }

    fn upsert(&mut self, item: Item) {
        if let Body::You { random_id, .. } = &item.body {
            self.unsent.retain(|(id, _)| id != random_id);
            self.pending = None;
        }
        if matches!(item.body, Body::Agent { .. }) {
            self.turn.text.clear();
        }
        if self.waiting.as_ref().is_some_and(|w| w.id == item.id) {
            self.waiting = None;
        }
        match self.items.binary_search_by_key(&item.id, |i| i.id) {
            Ok(at) => {
                if let Some(slot) = self.items.get_mut(at) {
                    *slot = item;
                }
            }
            Err(at) => {
                self.room_asks
                    .retain(|a| a.member != item.speaker || a.item.waits());
                self.items.insert(at, item);
            }
        }
    }

    fn upsert_room_ask(&mut self, ask: RoomAsk) {
        if let Some(slot) = self
            .room_asks
            .iter_mut()
            .find(|a| a.session == ask.session && a.item.id == ask.item.id)
        {
            *slot = ask;
        } else {
            self.room_asks.push(ask);
        }
    }

    /// What the chat pane draws at `clock`.
    #[must_use]
    pub fn rows(&self, clock: Clock) -> Vec<Row> {
        rows::rows(self, clock)
    }
}

#[cfg(test)]
mod tests;
