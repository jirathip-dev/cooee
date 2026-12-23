use std::{
    sync::{
        Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use cooee_core::{
    Body, Change, Queued, ShedError, Streamed,
    api::StreamEvent,
    shed_proto::{self, Event},
};

use crate::push::Note;

use super::live::{After, Live};
use super::{Hub, HubError, Out, STUCK, lock, now};

/// What a page subscription starts with: replayed events, or a reset (the page reloads its slice).
#[derive(Debug, Clone, PartialEq)]
pub enum Resume {
    /// The events after the cursor, oldest first; then the live ones follow.
    Replay(Vec<Out>),
    /// The cursor is too old: send [`StreamEvent::Reset`] and end the stream.
    Reset,
}

#[derive(Default)]
pub(super) struct State {
    shed_version: AtomicBool,
}

impl Hub {
    /// Reattaches and follows shed's events until the stream ends; `last` is the newest seq seen, `said` the last
    /// error noted (so a lasting one is noted once). The follower worker calls it again a second later. It holds
    /// the hub only for one event at a time, looking each second while shed is quiet, so a dropped hub is freed
    /// (and its stream closed) while shed still runs; false once the hub is gone.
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
        for item in events {
            let Some(h) = hub.upgrade() else { return false };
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
        self.push.send(&Note {
            title: "cooee".to_owned(),
            body,
            tag: "shed".to_owned(),
            url: "/".to_owned(),
            item: 0,
            category: crate::push::Category::Open,
            level: crate::push::Level::Active,
        });
        version
    }

    /// Applies one shed event to the thread whose terminal it names.
    pub fn apply(&self, event: Event) {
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
        if live.stuck {
            live.stuck = false;
            "working".clone_into(&mut live.chat.turn.state);
            live.chat.turn.note = None;
            changes.push(Change::State(live.chat.turn.clone()));
        }
        let was = live.chat.turn.state.clone();
        let cancelled = matches!(
            &event.kind,
            shed_proto::EventKind::Reply { stop_reason, .. } if stop_reason == "cancelled"
        );
        changes.extend(self.apply_event(live, event));
        if was != "limited" && live.chat.turn.state == "limited" {
            changes.extend(self.capped(live).map(Change::Item));
        }
        let chunk = changes.iter().any(is_chunk);
        if let Some(sent) = live.sent.take_if(|_| chunk) {
            cooee_core::perf::first_token(&live.meta.id, &live.meta.agent, sent);
        }
        let reply = changes.iter().find_map(|c| match c {
            Change::Item(i) if matches!(&i.body, Body::Agent { stop_reason, .. } if stop_reason != "cancelled") => {
                Some(i.body.clone())
            }
            _ => None,
        });
        if reply.is_some() {
            self.uncapped(live);
        }
        let seat = (live.meta.room.clone(), live.meta.profile.clone());
        let asked = if live.meta.asked_by.is_empty() {
            super::fresh::key(&live.meta.id)
        } else {
            format!("{}>{}", live.meta.asked_by, seat.1)
        };
        if !live.meta.asked_by.is_empty()
            && (cancelled || live.chat.turn.state == "ended" && reply.is_none())
        {
            lock(&self.areas.ask.asks).remove(&asked);
        }
        let next = live
            .publish(self, changes)
            .map_err(HubError::from)
            .and_then(|()| self.drain(live));
        Some(After {
            next,
            reply,
            seat,
            asked,
        })
    }

    fn apply_event(&self, live: &mut Live, event: Event) -> Vec<Change> {
        let read = |c: &cooee_core::action::Call| self.providers.action(&live.meta.agent, c);
        match event.kind {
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
            k => live.chat.apply(now(), event.seq, k, &read),
        }
    }

    pub(super) fn after(&self, live: &Mutex<Live>, after: Option<After>) {
        let Some(After {
            next,
            reply,
            seat,
            asked,
        }) = after
        else {
            return;
        };
        let done = next.and_then(|q| self.send_next(live, q));
        let done = match reply {
            Some(body) if !seat.0.is_empty() => done.and(self.replied(&seat.0, &seat.1, body)),
            Some(Body::Agent { text, .. }) => done.and(self.finish_exchange(&asked, text)),
            _ => done,
        };
        if let Err(e) = done {
            cooee_core::note!("cooee: {e}");
        }
    }

    pub(super) fn drain(&self, live: &mut Live) -> Result<Option<Queued>, HubError> {
        let between = !matches!(
            live.chat.turn.state.as_str(),
            "working" | "blocked" | "ended"
        );
        if !between || live.meta.queue.is_empty() || live.meta.closed || !live.sending.is_empty() {
            return Ok(None);
        }
        let next = live.meta.queue.remove(0);
        self.queued(live)?;
        Ok(Some(next))
    }

    pub(super) fn send_next(
        &self,
        live: &Mutex<Live>,
        next: Option<Queued>,
    ) -> Result<(), HubError> {
        next.map_or(Ok(()), |q| self.deliver(live, q, "").map(drop))
    }

    pub(super) fn queued(&self, live: &mut Live) -> Result<(), HubError> {
        self.save(live)?;
        let queue = live.meta.queue.clone();
        live.emit(StreamEvent::Queue(queue));
        Ok(())
    }

    /// Surfaces each working turn with no shed event for 30 minutes before `now` as needs-you, once: the thread shows blocked with a note, and a push says so.
    pub fn watch(&self, now: u64) {
        self.deadlines(now);
        self.expire(now);
        for live in self.all() {
            let mut live = lock(&live);
            if live.stuck || live.chat.turn.state != "working" || now < live.moved + STUCK {
                continue;
            }
            live.stuck = true;
            "blocked".clone_into(&mut live.chat.turn.state);
            live.chat.turn.note = Some("no progress for 30 minutes".to_owned());
            let item = live.chat.items.last().map_or(0, |i| i.id);
            let said = (
                "needs",
                live.meta.agent.as_str(),
                "no progress for 30 minutes",
            );
            let n = Note::new(&live.meta, said, item);
            if !live.meta.muted_at(now)
                && let Some(n) = self.routed(&live.meta, n)
            {
                self.push.send(&n);
            }
            let turn = live.chat.turn.clone();
            if let Err(e) = live.publish(self, vec![Change::State(turn)]) {
                cooee_core::note!("cooee: {e}");
            }
        }
    }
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
