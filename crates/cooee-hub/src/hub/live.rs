use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

use cooee_core::{
    Body, Change, Chat, Failure, Item, Kind, Queued, RoomTurn, StoreError, Thread, Turn,
    api::{StreamEvent, TextChunk},
    shed_proto::Event,
};
use tokio::sync::broadcast;

use super::glance::{Glance, glance};
use super::{Hub, HubError, Out, now, queue::Again, reattach::Reach, rooms, send::Proof};
use crate::push::note;

pub(super) static REV: AtomicU64 = AtomicU64::new(0);

pub(super) const REPLAY: u64 = 5 * 60 * 1000;

const TEXT_TICK: u64 = 40;

pub(super) const IDLE: u64 = 10 * 60 * 1000;

pub(super) struct Live {
    pub(super) meta: Thread,
    pub(super) chat: Chat,
    pub(super) applied: u64,
    pub(super) ring: VecDeque<(u64, Out)>,
    pub(super) trimmed: u64,
    pub(super) unsent: String,
    pub(super) text_at: u64,
    pub(super) flushing: bool,
    pub(super) tx: Option<broadcast::Sender<Out>>,
    pub(super) macs: Arc<()>,
    pub(super) was: String,
    pub(super) moved: u64,
    pub(super) stuck: bool,
    pub(super) reach: Reach,
    pub(super) sent: Option<Instant>,
    pub(super) waiting: bool,
    pub(super) giving: Option<rooms::Giving>,
    pub(super) sure: rooms::Sure,
    pub(super) turns: rooms::Turns,
    pub(super) asks: rooms::OpenAsks,
    pub(super) used: u64,
    pub(super) unloaded: Option<Glance>,
    pub(super) sending: Vec<String>,
    pub(super) again: HashMap<String, Again>,
    pub(super) proof: Proof,
    pub(super) held: Vec<Event>,
    pub(super) doing: String,
}

pub(super) struct After {
    pub(super) next: Result<Option<Queued>, HubError>,
    pub(super) reply: Option<Body>,
    pub(super) failure: Option<String>,
    pub(super) member: Option<(Thread, rooms::Whose)>,
    pub(super) asked: String,
}

impl Live {
    pub(super) fn new(meta: Thread, chat: Chat) -> Self {
        Self {
            applied: chat.seq(),
            was: chat.turn.state.clone(),
            turns: rooms::Turns::kept(&meta),
            meta,
            chat,
            ring: VecDeque::new(),
            trimmed: 0,
            unsent: String::new(),
            text_at: 0,
            flushing: false,
            tx: None,
            macs: Arc::default(),
            moved: now(),
            stuck: false,
            reach: Reach::default(),
            sent: None,
            waiting: false,
            giving: None,
            sure: rooms::Sure::default(),
            asks: rooms::OpenAsks::default(),
            used: now(),
            unloaded: None,
            sending: Vec::new(),
            again: HashMap::new(),
            proof: Proof::default(),
            held: Vec::new(),
            doing: String::new(),
        }
    }

    pub(super) fn watched(&self) -> bool {
        self.tx.as_ref().is_some_and(|t| t.receiver_count() > 0)
    }

    pub(super) fn viewed(&self, hub: &Hub) -> bool {
        let streams = self
            .tx
            .as_ref()
            .map_or(0, broadcast::Sender::receiver_count);
        streams >= Arc::strong_count(&self.macs) || hub.mac_shows(&self.meta.id, now())
    }

    pub(super) fn turn(&self) -> Turn {
        let mut turn = self.chat.turn.clone();
        if self.meta.kind == Kind::Room {
            let state = if !self.asks.open.is_empty() {
                "blocked"
            } else if !self.meta.round.is_empty() {
                "working"
            } else if self.chat.items.is_empty() && self.unloaded.is_none() {
                ""
            } else {
                "done"
            };
            state.clone_into(&mut turn.state);
        }
        turn
    }

    pub(super) fn failure(&self, was: &str) -> Option<String> {
        let failure = Failure::of(&self.chat.turn, &self.chat.items);
        failure
            .filter(|_| was != self.chat.turn.state)
            .map(|f| f.why)
    }

    pub(super) fn taking(&self) -> Option<RoomTurn> {
        self.meta.round.first().map(|t| RoomTurn {
            doing: self.doing.clone(),
            ..t.clone()
        })
    }

    pub(super) fn fill(&mut self, items: Vec<Item>) {
        let mut chat = Chat::from_versions(items);
        chat.turn = std::mem::take(&mut self.chat.turn);
        self.applied = self.applied.max(chat.seq());
        self.chat = chat;
        self.unloaded = None;
    }

    pub(super) fn trim(&mut self, now: u64) {
        while let Some((_, out)) = self.ring.pop_front_if(|(at, _)| *at + REPLAY < now) {
            self.trimmed = out.rev;
        }
    }

    pub(super) fn unload(&mut self, now: u64) {
        let turn = &self.chat.turn;
        let busy = matches!(turn.state.as_str(), "working" | "connecting" | "blocked")
            || !turn.text.is_empty()
            || self.pending().is_some()
            || self.sent.is_some()
            || self.giving.is_some()
            || !self.sending.is_empty()
            || self.unproven()
            || !self.held.is_empty()
            || self.watched();
        if self.unloaded.is_some() || busy || now < self.used + IDLE {
            return;
        }
        self.unloaded = Some(glance(self));
        let turn = std::mem::take(&mut self.chat.turn);
        self.chat = Chat::default();
        self.chat.turn = turn;
        self.ring.shrink_to_fit();
        self.tx = None;
    }

    pub(super) fn text(&mut self, at: u64, text: &str) -> bool {
        self.unsent.push_str(text);
        if at >= self.text_at + TEXT_TICK {
            self.flush(at);
        }
        let schedule = !self.unsent.is_empty() && !self.flushing;
        self.flushing |= schedule;
        schedule
    }

    pub(super) fn tick(&mut self, at: u64) -> Option<u64> {
        let due = self.text_at + TEXT_TICK;
        if !self.unsent.is_empty() && at < due {
            return Some(due);
        }
        self.flush(at);
        self.flushing = false;
        None
    }

    pub(super) fn flush(&mut self, at: u64) {
        if !self.unsent.is_empty() {
            self.text_at = at;
            let text = std::mem::take(&mut self.unsent);
            self.emit(StreamEvent::Text(TextChunk { text }));
        }
    }

    pub(super) fn emit(&mut self, event: StreamEvent) {
        if !event.is_text() && !self.unsent.is_empty() {
            self.flush(now());
        }
        let out = Out {
            rev: REV.fetch_add(1, Ordering::Relaxed) + 1,
            event,
        };
        let at = now();
        self.trim(at);
        self.ring.push_back((at, out.clone()));
        if let Some(tx) = &self.tx {
            tx.send(out).ok();
        }
    }

    pub(super) fn note(&mut self, hub: &Hub, text: String) -> Result<(), StoreError> {
        let item = self.chat.push(now(), 0, Body::Note { text });
        self.publish(hub, vec![Change::Item(item)])
    }

    fn card(&mut self, hub: &Hub, card: &mut Item) {
        if !self.meta.room.is_empty() {
            card.speaker.clone_from(&self.meta.profile);
            if let Some(c) = self.chat.items.iter_mut().find(|c| c.id == card.id) {
                c.speaker.clone_from(&card.speaker);
            }
            hub.room_ask(&self.meta, self.turns.running(), card.clone());
        }
        if closed(&card.body) {
            hub.settled(&self.meta, card.id);
        }
    }

    pub(super) fn publish(&mut self, hub: &Hub, changes: Vec<Change>) -> Result<(), StoreError> {
        let store = &hub.store;
        for mut change in changes {
            if let Change::Item(i) = &mut change
                && matches!(i.body, Body::Approval { .. })
            {
                self.card(hub, i);
            }
            let watched = self.viewed(hub);
            let beat = self.meta.routine.as_ref();
            if beat.is_some_and(|r| r.id == cooee_core::agents::HEARTBEAT) {
                if let Change::State(t) = &change
                    && t.state != self.was
                    && matches!(t.state.as_str(), "done" | "error")
                {
                    hub.beat_end(&self.meta, &self.chat, t);
                }
            } else if let who = (|| hub.who(&self.meta))
                && let Some(n) = note(&self.meta, &self.chat, &change, &self.was, who, now())
                && let Some(n) = hub.routed(&self.meta, self.turns.running(), n)
            {
                hub.tell(&self.meta.profile, &n, watched);
            }
            if let Change::State(turn) = &change {
                self.was.clone_from(&turn.state);
            }
            match change {
                Change::Item(item) => {
                    if acknowledged(&item.body) {
                        store.append(&self.meta.id, &item)?;
                    } else {
                        store.queue(&self.meta.id, &item)?;
                    }
                    let agent = matches!(item.body, Body::Agent { .. });
                    self.emit(StreamEvent::Item(item));
                    if agent {
                        self.ring.retain(|(_, o)| !o.event.is_text());
                    }
                }
                Change::Text(text) => {
                    if self.text(now(), &text) {
                        hub.texts.send(self.meta.id.clone()).ok();
                    }
                }
                Change::State(turn) => self.emit(StreamEvent::State(turn)),
            }
        }
        if !self.meta.room.is_empty() {
            let doing = self.chat.turn.doing.as_deref();
            hub.room_doing(&self.meta, doing.unwrap_or_default());
        }
        hub.relist(self);
        Ok(())
    }
}

fn closed(body: &Body) -> bool {
    matches!(body, Body::Approval { chosen, card, .. } if chosen.is_some() || card.line.is_some())
}

fn acknowledged(body: &Body) -> bool {
    match body {
        Body::You { .. } | Body::Agent { .. } => true,
        Body::Approval { tapped, chosen, .. } => tapped.is_some() || chosen.is_some(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use cooee_core::{Chat, Thread};
    use tokio::sync::broadcast;

    use super::super::tests::{joined, texts};
    use super::*;

    #[test]
    fn five_hundred_chunks_in_a_second_are_at_most_thirty_text_events() {
        let mut live = Live::new(Thread::default(), Chat::default());
        let mut rx = live.tx.insert(broadcast::channel(1024).0).subscribe();
        let t0 = 1_000_000;
        let chunks: Vec<String> = (0..500).map(|i| format!("c{i} ")).collect();
        for (at, chunk) in (t0..).step_by(2).zip(&chunks) {
            live.text(at, chunk);
        }
        live.emit(StreamEvent::State(cooee_core::Turn::default()));
        let outs = texts(&mut rx);
        let text = outs.iter().filter(|o| o.event.is_text()).count();
        assert!(text <= 30, "{text} text events");
        assert_eq!(joined(&outs), chunks.concat());
        assert_eq!(outs.last().unwrap().event.name(), "state");
    }

    #[test]
    fn a_held_chunk_goes_out_on_the_tick() {
        let mut live = Live::new(Thread::default(), Chat::default());
        let mut rx = live.tx.insert(broadcast::channel(16).0).subscribe();
        let t0 = 1_000_000;
        assert!(!live.text(t0, "a"));
        assert!(live.text(t0 + 1, "b"));
        assert!(!live.text(t0 + 2, "c"));
        assert_eq!(live.tick(t0 + 3), Some(t0 + 40));
        assert_eq!(joined(&texts(&mut rx)), "a");
        assert_eq!(live.tick(t0 + 40), None);
        assert_eq!(joined(&texts(&mut rx)), "bc");
        assert!(live.text(t0 + 41, "d"));
    }
}
