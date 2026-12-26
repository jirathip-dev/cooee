use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
};

use cooee_core::{
    Thread,
    agents::{self, Notify},
    api::{Alert, AlertOver, Here, StreamEvent},
};
use tokio::sync::broadcast;

use super::{Hub, lock, now};
use crate::push::{Category, Level, Note};

const LEASE: u64 = 20_000;

const REPLAY: u64 = 5 * 60 * 1000;

const KEPT: usize = 64;

/// One alert sent to the Macs, or the end of one, by its place in the stream.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub id: u64,
    pub event: StreamEvent,
    to: Option<String>,
}

impl Told {
    const fn alert(&self) -> Option<&Alert> {
        match &self.event {
            StreamEvent::Alert(alert) => Some(alert),
            _ => None,
        }
    }

    fn tag(&self) -> Option<&str> {
        match &self.event {
            StreamEvent::Alert(alert) => Some(&alert.tag),
            StreamEvent::AlertOver(over) => Some(&over.tag),
            _ => None,
        }
    }

    /// Whether it is for `device`: the Mac in use gets it, or every Mac while none is.
    #[must_use]
    pub fn reaches(&self, device: &str) -> bool {
        self.to.as_deref().is_none_or(|d| d == device)
    }
}

#[derive(Default)]
struct Mac {
    streams: usize,
    until: u64,
    used: u64,
    here: Here,
}

#[derive(Default)]
struct Macs {
    open: HashMap<String, Mac>,
    kept: VecDeque<Told>,
    last: u64,
}

impl Macs {
    fn in_use(&self, at: u64) -> Option<String> {
        let here = self
            .open
            .iter()
            .filter(|(_, m)| m.streams > 0 && m.here.alerts && at < m.until);
        here.max_by_key(|(device, m)| (m.used, *device))
            .map(|(device, _)| device.clone())
    }

    fn keep(&mut self, alert: Alert, at: u64) -> Told {
        let to = self.in_use(at);
        self.push(StreamEvent::Alert(alert), to, at)
    }

    fn over(&mut self, tag: String, at: u64) -> Option<Told> {
        let last = self.kept.iter().rfind(|t| t.tag() == Some(&tag));
        if last.is_some_and(|t| t.alert().is_none()) {
            return None;
        }
        self.kept.retain(|t| t.tag() != Some(&tag));
        Some(self.push(StreamEvent::AlertOver(AlertOver { tag }), None, at))
    }

    fn push(&mut self, event: StreamEvent, to: Option<String>, at: u64) -> Told {
        self.last = at.max(self.last + 1);
        let told = Told {
            id: self.last,
            event,
            to,
        };
        self.kept.push_back(told.clone());
        while self.kept.len() > KEPT || self.kept.front().is_some_and(|t| t.id + REPLAY < at) {
            self.kept.pop_front();
        }
        told
    }
}

pub(super) struct State {
    macs: Mutex<Macs>,
    tx: broadcast::Sender<Told>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            macs: Mutex::default(),
            tx: broadcast::channel(KEPT).0,
        }
    }
}

/// A Mac's open alert stream: once its last one closes, that Mac is no longer in use.
pub struct Listening {
    hub: Arc<Hub>,
    device: String,
    /// Where the stream starts.
    pub from: u64,
    /// What the Mac missed since the place it asked for.
    pub missed: Vec<Told>,
    pub rx: broadcast::Receiver<Told>,
}

impl Drop for Listening {
    fn drop(&mut self) {
        let mut macs = lock(&self.hub.areas.macs.macs);
        if let Some(mac) = macs.open.get_mut(&self.device) {
            mac.streams = mac.streams.saturating_sub(1);
            if mac.streams == 0 {
                macs.open.remove(&self.device);
            }
        }
    }
}

impl Hub {
    /// Opens `device`'s alert stream, with the last five minutes' alerts after place `since` (none: from now on), but none of a chat muted since.
    #[must_use]
    pub fn listen(self: &Arc<Self>, device: &str, since: Option<u64>) -> Listening {
        let muted = |id: &str| self.thread(id).is_ok_and(|(t, _)| t.muted_at(now()));
        let mut macs = lock(&self.areas.macs.macs);
        macs.open.entry(device.to_owned()).or_default().streams += 1;
        let from = since.unwrap_or(macs.last).min(macs.last);
        let fresh = |t: &&Told| t.id > from && t.id + REPLAY >= now() && t.reaches(device);
        let mut listening = Listening {
            hub: Arc::clone(self),
            device: device.to_owned(),
            from,
            missed: macs.kept.iter().filter(fresh).cloned().collect(),
            rx: self.areas.macs.tx.subscribe(),
        };
        drop(macs);
        let quiet = |t: &Told| t.alert().is_some_and(|a| muted(&a.thread));
        listening.missed.retain(|t| !quiet(t));
        listening
    }

    /// `device`'s owner uses it now (for 20 s unless it says so again) or left it (`None`). While it shows alerts and its alert stream is open they go only to it, or to the one touched last of several.
    pub fn mac_here(&self, device: &str, here: Option<Here>) {
        let at = now();
        let mut macs = lock(&self.areas.macs.macs);
        macs.open.retain(|_, m| m.streams > 0 || at < m.until);
        let mac = macs.open.entry(device.to_owned()).or_default();
        mac.until = if here.is_some() { at + LEASE } else { 0 };
        mac.here = here.unwrap_or_default();
        mac.used = at.saturating_sub(mac.here.idle);
    }

    pub(super) fn mac_shows(&self, chat: &str, at: u64) -> bool {
        let macs = lock(&self.areas.macs.macs);
        let mut here = macs.open.values().filter(|m| at < m.until);
        here.any(|m| m.here.chat.as_deref() == Some(chat))
    }

    pub(super) fn settled(&self, meta: &Thread, item: u64) {
        let chat = Some(&meta.room).filter(|r| !r.is_empty());
        let tag = Alert::card_tag(chat.unwrap_or(&meta.id), &meta.id, item);
        let mut macs = lock(&self.areas.macs.macs);
        if let Some(told) = macs.over(tag, now()) {
            self.areas.macs.tx.send(told).ok();
        }
    }

    pub(super) fn untell(&self, chat: &str) {
        let about = |t: &Told| t.alert().is_some_and(|a| a.thread == chat);
        lock(&self.areas.macs.macs).kept.retain(|t| !about(t));
    }

    pub(super) fn mac_in_use(&self, at: u64) -> bool {
        lock(&self.areas.macs.macs).in_use(at).is_some()
    }

    pub(super) fn tell(&self, persona: &str, note: &Note, watched: bool) {
        let owner = note.level == Level::TimeSensitive;
        let agent = agents::find(self.config_dir(), &self.data, persona);
        let level = match agent {
            _ if persona.is_empty() => Notify::All,
            Ok(agent) => agent.notify_level(),
            Err(_) => Notify::Needs,
        };
        let mut in_use = false;
        if level != Notify::None {
            let mut macs = lock(&self.areas.macs.macs);
            let told = macs.keep(note.alert(), now());
            in_use = told.to.is_some();
            self.areas.macs.tx.send(told).ok();
        }
        let seen = watched && note.category == Category::Reply;
        if level.lets(owner) && !in_use && !seen {
            self.push.send(note);
        }
    }

    pub(super) fn who(&self, meta: &Thread) -> String {
        let personas = self.personas();
        let persona = personas.iter().find(|p| p.id == meta.profile);
        persona.map_or_else(|| meta.title.clone(), |p| p.name.clone())
    }
}

#[cfg(test)]
mod tests;
