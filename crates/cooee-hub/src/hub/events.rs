use std::{
    sync::{
        Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use cooee_core::{
    Body, Change, ShedError, Streamed,
    shed_proto::{self, Event},
};

use crate::push::Note;

use super::live::{After, Live};
use super::rooms::{Ends, Word};
use super::send::PROOF_WAIT;
use super::{Hub, HubError, Out, STUCK, fresh, lock, now};

/// What a page subscription starts with: replayed events, or a reset (the page reloads its slice).
#[derive(Debug, Clone, PartialEq)]
pub enum Resume {
    Replay(Vec<Out>),
    Reset,
}

#[derive(Default)]
pub(super) struct State {
    shed_version: AtomicBool,
}

impl Hub {
    pub(super) fn follow(hub: &Weak<Self>, last: &mut Option<u64>, said: &mut String) -> bool {
        let Some(h) = hub.upgrade() else { return false };
        let stream = h.reattach().and_then(|since| h.shed.events(last.or(since)));
        let events = match stream {
            Ok(events) => events.tick(Duration::from_secs(1)),
            Err(e) => {
                if e.to_string() != *said {
                    *said = e.to_string();
                    if !h.shed_seen(Some(&e)) {
                        cooee_core::note!("cooee: {said}");
                    }
                }
                return true;
            }
        };
        h.shed_seen(None);
        said.clear();
        drop(h);
        let mut due = now() + PROOF_WAIT;
        for item in events {
            let Some(h) = hub.upgrade() else { return false };
            let quiet = matches!(item, Streamed::Quiet);
            match item {
                Streamed::Item(event) => {
                    *last = Some(event.seq);
                    h.apply(event);
                }
                Streamed::Reset(seq) | Streamed::Lagged(seq) => {
                    *last = Some(seq);
                    if let Err(e) = h.reattach() {
                        cooee_core::note!("cooee: {e}");
                        break;
                    }
                }
                Streamed::Quiet => {}
                Streamed::Skipped(line) => {
                    cooee_core::note!("cooee: dropped a shed event: {line}");
                }
            }
            if quiet || now() >= due {
                h.settle_unsure(now());
                h.finish_starts();
                h.finish_summaries();
                due = now() + PROOF_WAIT;
            }
        }
        true
    }

    pub(super) fn shed_seen(&self, error: Option<&ShedError>) -> bool {
        let version = matches!(error, Some(ShedError::Version { .. }));
        if error.is_some() && !version
            || self
                .areas
                .events
                .shed_version
                .swap(version, Ordering::SeqCst)
                == version
        {
            return version;
        }
        let body = error.map_or(
            "shed speaks this build's protocol again".to_owned(),
            ToString::to_string,
        );
        cooee_core::note!("cooee: {body}");
        let note = Note {
            title: "cooee".to_owned(),
            body,
            tag: "shed".to_owned(),
            url: "/".to_owned(),
            item: 0,
            category: crate::push::Category::Open,
            level: crate::push::Level::Active,
            ask: None,
        };
        self.tell("", &note, false);
        version
    }

    /// Applies one shed event to the thread whose terminal it names.
    pub fn apply(&self, event: Event) {
        if lock(&self.discarded).contains(&event.name) {
            return;
        }
        let Some(found) = lock(&self.terminals).get(&event.name).cloned() else {
            return;
        };
        let mut live = lock(&found);
        if !live.sending.is_empty() {
            live.held.push(event);
            return;
        }
        if let Err(e) = self.load(&mut live) {
            cooee_core::note!("cooee: {e}");
            return;
        }
        let after = self.applied(&mut live, event);
        drop(live);
        self.after(&found, after);
    }

    pub(super) fn applied(&self, live: &mut Live, event: Event) -> Option<After> {
        if event.seq <= live.applied {
            return None;
        }
        live.applied = event.seq;
        if event.replay {
            return None;
        }
        live.moved = now();
        let mut changes = Vec::new();
        changes.extend(live.back());
        if std::mem::take(&mut live.stuck) && live.turning() {
            "working".clone_into(&mut live.chat.turn.state);
            live.chat.turn.note = None;
            changes.push(Change::State(live.chat.turn.clone()));
        }
        let was = live.chat.turn.state.clone();
        let cancelled = matches!(
            &event.kind,
            shed_proto::EventKind::Reply { stop_reason, .. } if stop_reason == "cancelled"
        );
        let told = fresh::Told::of(&event.kind);
        let ends = Ends::of(&event.kind);
        changes.extend(self.apply_event(live, event));
        if was != "limited" && live.chat.turn.state == "limited" {
            changes.extend(self.capped(live).map(Change::Item));
        }
        let chunk = changes.iter().any(is_chunk);
        if let Some(sent) = live.sent.take_if(|_| chunk) {
            cooee_core::perf::first_token(&live.meta.id, &live.meta.agent, sent);
        }
        let reply = changes.iter().find_map(answer);
        if reply.is_some() {
            self.uncapped(live);
            self.unhide(live);
        }
        let asked = if live.meta.asked_by.is_empty() {
            changes.extend(self.summing(live, &was, told));
            String::new()
        } else {
            self.asked_for(
                live,
                cancelled || reply.is_none() && live.chat.turn.state == "ended",
            )
        };
        let next = live
            .publish(self, changes)
            .map_err(HubError::from)
            .map(|()| Self::drain(live, now()));
        let failure = live.failure(&was);
        Some(After {
            next,
            member: live.speaks(self, (ends, &was), reply.is_some() || failure.is_some()),
            reply,
            failure,
            asked,
        })
    }

    fn asked_for(&self, live: &Live, unanswered: bool) -> String {
        let key = format!("{}>{}", live.meta.asked_by, live.meta.profile);
        if unanswered {
            lock(&self.areas.ask.asks).remove(&key);
        }
        key
    }

    fn apply_event(&self, live: &mut Live, event: Event) -> Vec<Change> {
        let read = |c: &cooee_core::action::Call| self.providers.action(&live.meta.agent, c);
        match event.kind {
            shed_proto::EventKind::Turn { prompt, .. } => {
                self.taken(live, &prompt);
                Vec::new()
            }
            shed_proto::EventKind::Exited { .. } | shed_proto::EventKind::Killed
                if live.reach.left =>
            {
                Vec::new()
            }
            k if !live.meta.profile.is_empty()
                && matches!(&k, shed_proto::EventKind::ApprovalRequest { id, .. } if !id.is_empty()) =>
            {
                self.asked(live, event.seq, k)
            }
            shed_proto::EventKind::Exited { code: Some(c) }
                if !matches!(live.chat.turn.state.as_str(), "ended" | "unconnected")
                    && let Some(said) = self.exit_said(&live.meta.agent, &event.name, c) =>
            {
                live.chat.ended(now(), event.seq, said)
            }
            shed_proto::EventKind::Flow { fact, .. }
                if fact == "lost" && live.turning() && !live.reach.restarting =>
            {
                live.lose(event.seq)
            }
            k => {
                let shown = live.pending().and(live.chat.turn.note.clone());
                let changes = live.chat.apply(now(), event.seq, k, &read);
                live.still_waits(shown, changes)
            }
        }
    }

    pub(super) fn after(&self, live: &Mutex<Live>, after: Option<After>) {
        let Some(After {
            next,
            reply,
            failure,
            member,
            asked,
        }) = after
        else {
            return;
        };
        let done = next.and_then(|q| self.send_queued(live, q));
        let word = reply.clone().map(|body| Word::Reply(Box::new(body)));
        let word = word.or(failure.map(Word::Failed));
        let done = match (member, word, reply) {
            (Some((member, whose)), Some(word), _) => done.and(self.told(&member, whose, word)),
            (None, _, Some(Body::Agent { text, .. })) => {
                done.and(self.finish_exchange(&asked, text))
            }
            _ => done,
        };
        if let Err(e) = done {
            cooee_core::note!("cooee: {e}");
        }
    }

    /// Surfaces each working turn with no shed event for 30 minutes before `now` as needs-you, once: the thread shows blocked with a note, and a push says so.
    pub fn watch(&self, now: u64) {
        self.discard_there();
        self.look_again();
        self.deadlines(now);
        self.expire(now);
        self.drop_abandoned();
        self.settle_unsure(now);
        self.lost_screen();
        self.send_waiting(now);
        for live in self.all() {
            let mut live = lock(&live);
            if live.stuck || live.chat.turn.state != "working" || now < live.moved + STUCK {
                continue;
            }
            live.stuck = true;
            "blocked".clone_into(&mut live.chat.turn.state);
            live.chat.turn.note = Some("no progress for 30 minutes".to_owned());
            let item = live.chat.items.last().map_or(0, |i| i.id);
            let who = self.who(&live.meta);
            let said = ("needs", who.as_str(), "no progress for 30 minutes");
            let n = Note::new(&live.meta, said, item);
            if !live.meta.muted_at(now)
                && let Some(n) = self.routed(&live.meta, live.turns.running(), n)
            {
                self.tell(&live.meta.profile, &n, false);
            }
            let turn = live.chat.turn.clone();
            if let Err(e) = live.publish(self, vec![Change::State(turn)]) {
                cooee_core::note!("cooee: {e}");
            }
        }
    }
}

fn answer(c: &Change) -> Option<Body> {
    let Change::Item(i) = c else { return None };
    let said = matches!(&i.body, Body::Agent { stop_reason, .. } if stop_reason != "cancelled");
    said.then(|| i.body.clone())
}

fn is_chunk(c: &Change) -> bool {
    match c {
        Change::Text(_) => true,
        Change::Item(i) => matches!(i.body, Body::Agent { .. }),
        Change::State(_) => false,
    }
}

#[cfg(test)]
mod tests;
