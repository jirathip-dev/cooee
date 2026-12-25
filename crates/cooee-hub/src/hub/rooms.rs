use std::{path::PathBuf, sync::OnceLock};

use cooee_core::{
    Body, Item, Kind, Member, Thread,
    agents::{self, Agent, Notify},
    api::{RoomAsk, RoomStop, StreamEvent},
};

use super::{Hub, HubError, Recipe, lock, now};
use crate::push::{Level, Note};

mod round;

fn stop(reason: &str) -> StreamEvent {
    StreamEvent::RoomStop(RoomStop {
        reason: reason.to_owned(),
    })
}

#[derive(Debug, Default)]
pub(super) struct OpenAsks {
    pub(super) open: Vec<RoomAsk>,
    pub(super) paused: u64,
}

/// How a room member's session starts, given its persona: its agent, folder and recipe.
pub type Starter =
    Box<dyn Fn(&Hub, &str) -> Result<(String, PathBuf, Recipe), HubError> + Send + Sync>;

const MEMBERS: usize = 5;

const OWNER: &str = "owner";

const TURNS: usize = 6;

pub(super) const DEADLINE: u64 = 10 * 60 * 1000;

const PASS: &str = "[pass]";

const WIND_DOWN: &str = "(This is the last turn on the owner's message: wind down; naming a member starts no more turns.)";

fn mentions(text: &str) -> impl Iterator<Item = String> {
    text.match_indices('@').filter_map(|(at, _)| {
        let before = text[..at].chars().next_back();
        if before.is_some_and(char::is_alphanumeric) {
            return None;
        }
        let word: String = text[at + 1..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || "-_".contains(*c))
            .collect();
        Some(key(&word))
    })
}

fn key(s: &str) -> String {
    s.replace(' ', "").to_lowercase()
}

fn named(text: &str, members: &[Member], names: &[Agent]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in mentions(text) {
        let hit = members.iter().find(|m| {
            key(&m.persona) == word
                || names
                    .iter()
                    .any(|p| p.id == m.persona && key(&p.name) == word)
        });
        if let Some(m) = hit.filter(|m| !out.contains(&m.persona)) {
            out.push(m.persona.clone());
        }
    }
    out
}

fn addresses_owner(text: &str) -> bool {
    mentions(text).any(|w| w == "you" || w == OWNER)
}

fn unheard(items: &[Item], heard: u64, persona: &str, names: &[Agent]) -> Vec<String> {
    items
        .iter()
        .filter(|i| i.id > heard && i.speaker != persona)
        .filter_map(|i| match &i.body {
            Body::You { text, .. } | Body::Agent { text, .. } => {
                Some(format!("[{}]: {text}", display(names, &i.speaker)))
            }
            _ => None,
        })
        .collect()
}

fn display(names: &[Agent], id: &str) -> String {
    match names.iter().find(|p| p.id == id) {
        _ if id == OWNER => "Owner".to_owned(),
        Some(p) => p.name.clone(),
        None => id.to_owned(),
    }
}

pub(super) fn seated(room: &Thread) -> Vec<String> {
    room.members.iter().map(|m| m.persona.clone()).collect()
}

pub(super) fn said(names: &[Agent], speaker: &str, last: String) -> String {
    if speaker.is_empty() {
        last
    } else {
        let who = if speaker == OWNER {
            "You".to_owned()
        } else {
            display(names, speaker)
        };
        format!("{who}: {last}")
    }
}

fn refused(why: impl Into<String>) -> HubError {
    HubError::Refused(why.into())
}

#[derive(Default)]
pub(super) struct State {
    starter: OnceLock<Starter>,
}

impl Hub {
    pub(super) fn lets(&self, persona: &str, note: &Note) -> bool {
        let owner = note.level == Level::TimeSensitive;
        persona.is_empty()
            || agents::find(self.config_dir(), &self.data, persona)
                .map_or(Notify::Needs, |a| a.notify_level())
                .lets(owner)
    }

    pub(super) fn routed(&self, meta: &Thread, note: Note) -> Option<Note> {
        if !self.lets(&meta.profile, &note) {
            return None;
        }
        let room = Some(&meta.room).filter(|r| !r.is_empty());
        let Some(room) = room.and_then(|r| self.live(r).ok()) else {
            return Some(note);
        };
        let room = lock(&room);
        if room.meta.muted_at(now()) {
            return None;
        }
        let names = agents::list(self.config_dir(), &self.data);
        let last = room.chat.items.last().map_or(0, |i| i.id);
        Some(note.in_room(&room.meta, &display(&names, &meta.profile), last))
    }

    fn room_push(&self, room: &Thread, persona: &str, (key, line): (&str, &str), item: u64) {
        if room.muted_at(now()) {
            return;
        }
        let names = agents::list(self.config_dir(), &self.data);
        let name = display(&names, persona);
        let note = Note::new(room, (key, &name, line), item);
        if self.lets(persona, &note) {
            self.push.send(&note.in_room(room, &name, item));
        }
    }

    pub(super) fn room_ask(&self, meta: &Thread, item: Item) {
        let Ok(room) = self.live(&meta.room) else {
            return;
        };
        let mut l = lock(&room);
        let open = matches!(&item.body, Body::Approval { tapped: None, chosen: None, card, .. } if card.line.is_none());
        let (was, before) = (l.turn().state, l.asks.open.len());
        l.asks
            .open
            .retain(|a| a.session != meta.id || a.item.id != item.id);
        let ask = RoomAsk {
            member: meta.profile.clone(),
            session: meta.id.clone(),
            item,
        };
        l.emit(StreamEvent::RoomAsk(ask.clone()));
        let at = now();
        if open {
            l.asks.open.push(ask);
            l.asks.paused = if l.asks.paused == 0 {
                at
            } else {
                l.asks.paused
            };
        } else if l.asks.open.is_empty() && l.asks.paused > 0 {
            l.meta.asked_at += at.saturating_sub(l.asks.paused);
            l.asks.paused = 0;
            if let Err(e) = self.save(&l) {
                cooee_core::note!("cooee: room {}: {e}", l.meta.id);
            }
        }
        let turn = l.turn();
        if turn.state != was || l.asks.open.len() != before {
            l.emit(StreamEvent::State(turn));
            self.relist(&l);
        }
    }

    pub(super) fn room_doing(&self, meta: &Thread, doing: &str) {
        let Ok(room) = self.live(&meta.room) else {
            return;
        };
        let mut l = lock(&room);
        let mine = l
            .meta
            .round
            .first()
            .is_some_and(|t| t.member == meta.profile);
        if mine && l.doing != doing {
            doing.clone_into(&mut l.doing);
            if let Some(turn) = l.taking() {
                l.emit(StreamEvent::RoomTurn(turn));
            }
        }
    }

    pub(crate) fn set_starter(&self, starter: Starter) {
        self.areas.rooms.starter.set(starter).ok();
    }

    /// A new room of `members` (persona ids, in room order), titled `title` (empty: their names, until the first message); once per `random_id`.
    pub fn create_room(
        &self,
        title: &str,
        members: &[String],
        random_id: &str,
    ) -> Result<String, HubError> {
        if !(2..=MEMBERS).contains(&members.len()) {
            return Err(refused(format!("a room has 2 to {MEMBERS} members")));
        }
        for (i, m) in members.iter().enumerate() {
            if members.iter().take(i).any(|o| o == m) {
                return Err(refused(format!("{m} is in the room twice")));
            }
            self.joinable(m)?;
        }
        let title = Some(title.trim())
            .filter(|t| !t.is_empty())
            .map_or_else(|| self.untitled(members), str::to_owned);
        let members = members.iter().map(|p| Member {
            persona: p.clone(),
            ..Member::default()
        });
        let make = |id| Thread {
            id,
            title,
            kind: Kind::Room,
            members: members.collect(),
            random_id: random_id.to_owned(),
            ..Thread::default()
        };
        Ok(self.mint(random_id, make)?.0)
    }

    /// Adds persona `persona` to room `room` at room order `at` (`None`: its end), moves a member there, or (`remove`) takes it out and closes its session.
    pub fn member(
        &self,
        room: &str,
        persona: &str,
        remove: bool,
        to: Option<usize>,
    ) -> Result<Vec<String>, HubError> {
        if !remove {
            self.joinable(persona)?;
        }
        let live = self.live(room)?;
        let mut l = lock(&live);
        if l.meta.kind != Kind::Room {
            return Err(refused(format!("{room} isn't a room")));
        }
        let at = l.meta.members.iter().position(|m| m.persona == persona);
        let mut gone = String::new();
        match (at, remove) {
            (Some(at), true) => {
                gone = l.meta.members.remove(at).session;
                l.meta.round.retain(|t| t.member != persona);
            }
            (None, false) if l.meta.members.len() >= MEMBERS => {
                return Err(refused(format!("a room has at most {MEMBERS} members")));
            }
            (None, false) => {
                let seat = Member {
                    persona: persona.to_owned(),
                    ..Member::default()
                };
                let to = to.unwrap_or(usize::MAX).min(l.meta.members.len());
                l.meta.members.insert(to, seat);
            }
            (Some(at), false) if to.is_some_and(|to| to != at) => {
                let seat = l.meta.members.remove(at);
                let to = to.unwrap_or(at).min(l.meta.members.len());
                l.meta.members.insert(to, seat);
            }
            _ => return Ok(seated(&l.meta)),
        }
        self.save(&l)?;
        let members = seated(&l.meta);
        drop(l);
        if !gone.is_empty() {
            self.close(&gone)?;
        }
        Ok(members)
    }

    fn untitled(&self, members: &[String]) -> String {
        let names = agents::list(self.config_dir(), &self.data);
        let names: Vec<String> = members.iter().map(|m| display(&names, m)).collect();
        names.join(", ")
    }

    fn joinable(&self, persona: &str) -> Result<(), HubError> {
        agents::find(self.config_dir(), &self.data, persona)
            .map(drop)
            .map_err(|e| refused(e.to_string()))
    }
}

#[cfg(test)]
mod tests;
