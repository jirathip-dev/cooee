use std::sync::{Arc, Mutex};

use cooee_core::{Body, Change, Item, Reason, RoomTurn, agents, api::StreamEvent, plain};

use super::{
    DEADLINE, OWNER, OpenAsks, PASS, TURNS, addresses_owner, display, named, refused, seated, stop,
};
use crate::hub::{Hub, HubError, Upload, live::Live, lock, now};

const GO_ON: &str = "Send a message to go on.";

impl Hub {
    pub(in crate::hub) fn room_send(
        &self,
        live: &Arc<Mutex<Live>>,
        text: &str,
        random_id: &str,
        files: &[Upload],
    ) -> Result<Item, HubError> {
        let mut l = lock(live);
        if let Some(item) = Self::sent(&l, random_id) {
            return Ok(item);
        }
        let q = self.take(&l, text, random_id, files)?;
        let title = crate::hub::start::opening(&q.text);
        if l.chat.items.is_empty()
            && l.meta.title == self.untitled(&seated(&l.meta))
            && !title.is_empty()
        {
            l.meta.title = title;
        }
        let body = Body::You {
            text: q.text,
            random_id: q.random_id,
            files: q.files,
            routine: None,
            via: None,
            aside: false,
        };
        let item = l.chat.said(now(), 0, OWNER.to_owned(), body);
        let idle = l.meta.round.is_empty();
        let names = agents::list(self.config_dir(), &self.data);
        let mut turns = named(text, &l.meta.members, &names);
        let reason = if turns.is_empty() {
            turns = seated(&l.meta);
            Reason::Round
        } else {
            Reason::Mention
        };
        l.meta.round.truncate(1);
        let turns = turns
            .into_iter()
            .map(|member| RoomTurn::new(member, reason));
        l.meta.round.extend(turns);
        l.meta.taken = 0;
        l.meta.asked_at = now();
        self.save(&l)?;
        l.publish(self, vec![Change::Item(item.clone())])?;
        let turn = l.turn();
        l.emit(StreamEvent::State(turn));
        let id = l.meta.id.clone();
        drop(l);
        if idle {
            self.turns.send(id).map_err(|e| refused(e.to_string()))?;
        }
        Ok(item)
    }

    pub(in crate::hub) fn failed(
        &self,
        room: &str,
        persona: &str,
        why: &str,
    ) -> Result<(), HubError> {
        let live = self.live(room)?;
        let mut l = lock(&live);
        if l.taking().is_none_or(|t| t.member != persona) {
            return Ok(());
        }
        let names = agents::list(self.config_dir(), &self.data);
        let text = format!("{} couldn’t reply. {why}", display(&names, persona));
        let item = l.chat.push(now(), 0, Body::Note { text });
        self.room_push(&l, persona, ("fail", why), item.id);
        l.publish(self, vec![Change::Item(item)])?;
        drop(l);
        self.replied(room, persona, None)
    }

    pub(in crate::hub) fn replied(
        &self,
        room: &str,
        persona: &str,
        reply: impl Into<Option<Body>>,
    ) -> Result<(), HubError> {
        let live = self.live(room)?;
        let mut l = lock(&live);
        if l.meta.round.first().is_none_or(|t| t.member != persona) {
            return Ok(());
        }
        l.meta.round.remove(0);
        let mut changes = Vec::new();
        let mut capped = false;
        let reply = reply.into().filter(|b| match b {
            Body::Agent { text, .. } => text.trim() != PASS,
            _ => true,
        });
        if let Some(Body::Agent { text, .. }) = &reply {
            let names = agents::list(self.config_dir(), &self.data);
            for member in named(text, &l.meta.members, &names) {
                if member == persona || l.meta.round.iter().any(|t| t.member == member) {
                    continue;
                }
                if usize::from(l.meta.taken) + l.meta.round.len() >= TURNS {
                    capped = true;
                    continue;
                }
                let reason = Reason::Chained;
                l.meta.round.push(RoomTurn::new(member, reason));
            }
        }
        if let Some(body) = reply {
            let item = l.chat.said(now(), 0, persona.to_owned(), body);
            if let Body::Agent { text, .. } = &item.body {
                let text = plain(text);
                let first = text.lines().find(|l| !l.trim().is_empty());
                let first = first.unwrap_or_default();
                if addresses_owner(&text) {
                    self.room_push(&l, persona, ("needs", first), item.id);
                } else if l.meta.round.is_empty() {
                    self.room_push(&l, persona, ("done", first), item.id);
                }
            }
            changes.push(Change::Item(item));
        }
        if capped {
            let text = format!("They stopped after {TURNS} replies. {GO_ON}");
            changes.push(Change::Item(l.chat.push(now(), 0, Body::Note { text })));
            l.emit(stop("cap"));
        }
        if l.meta.round.is_empty() {
            l.meta.taken = 0;
        }
        self.save(&l)?;
        l.publish(self, changes)?;
        self.next_turn(&mut l)
    }

    pub(super) fn next_turn(&self, l: &mut Live) -> Result<(), HubError> {
        l.doing.clear();
        if l.meta.round.is_empty() {
            let turn = l.turn();
            l.emit(StreamEvent::State(turn));
            l.emit(stop("done"));
            return Ok(());
        }
        self.turns
            .send(l.meta.id.clone())
            .map_err(|e| refused(e.to_string()))
    }

    pub(in crate::hub) fn stop_round(
        &self,
        room: &str,
        why: &str,
        note: &str,
    ) -> Result<(), HubError> {
        let live = self.live(room)?;
        let mut l = lock(&live);
        let Some(turn) = l.meta.round.first().cloned() else {
            return Ok(());
        };
        l.meta.round.clear();
        l.asks = OpenAsks::default();
        self.save(&l)?;
        l.emit(stop(why));
        let text = Some(note.to_owned()).filter(|n| !n.is_empty());
        let note = text.map(|text| Change::Item(l.chat.push(now(), 0, Body::Note { text })));
        l.publish(self, note.into_iter().collect())?;
        let state = l.turn();
        l.emit(StreamEvent::State(state));
        let working = l.meta.members.iter().find(|m| m.persona == turn.member);
        let session = working.map_or_else(String::new, |m| m.session.clone());
        l.stopped_starting = working.is_some() && session.is_empty();
        drop(l);
        if session.is_empty() {
            Ok(())
        } else {
            self.cancel(&session)
        }
    }

    pub(in crate::hub) fn deadlines(&self, now: u64) {
        let due: Vec<String> = self
            .all()
            .iter()
            .filter_map(|live| {
                let l = lock(live);
                let due = !l.meta.round.is_empty()
                    && l.asks.paused == 0
                    && now >= l.meta.asked_at + DEADLINE;
                due.then(|| l.meta.id.clone())
            })
            .collect();
        for room in due {
            let note = format!("They stopped after 10 minutes. {GO_ON}");
            if let Err(e) = self.stop_round(&room, "deadline", &note) {
                cooee_core::note!("cooee: room {room}: {e}");
            }
        }
    }
}
