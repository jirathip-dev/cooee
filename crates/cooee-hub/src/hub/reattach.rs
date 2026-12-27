use std::sync::{Arc, Mutex};

use cooee_core::{
    Body, Calls as _, Change, Item, Kind, ShedError, Thread,
    api::StreamEvent,
    shed_proto::{ErrorCode, TerminalInfo},
};

use super::{
    Hub, HubError,
    away::machine,
    fresh::{Leaves, Refresh, Told},
    live::Live,
    lock, now,
    rooms::{Whose, Word},
};

const WAITS: &str = "The bots' computer is off or still starting. This goes on if the bot is still running when it is back. Turn it on with `cooee computer up` on the Mac, or press Stop.";
const STOPPED: &str = "The agent stopped.";
const RESTARTED: &str = "The agent stopped: the bots' computer started again.";
const CUT: &str = "Stopped while the bots' computer was off.";

#[derive(Default)]
pub(super) struct Reach {
    before: (String, Option<String>),
    pub(super) restarting: bool,
    pub(super) left: bool,
    pub(super) starting: bool,
    pub(super) refresh: Refresh,
    pub(super) leaves: Leaves,
    pub(super) asking: Arc<Mutex<()>>,
    pub(super) starts: Arc<Mutex<()>>,
    lost: String,
}

fn lost(terminal: &str) -> String {
    let there = machine(terminal).is_some();
    if there { RESTARTED } else { STOPPED }.to_owned()
}

fn followed(l: &Live) -> Option<String> {
    let over = matches!(l.chat.turn.state.as_str(), "ended" | "unconnected");
    let open = !l.meta.closed && l.meta.kind != Kind::Room && !over;
    open.then(|| l.meta.terminal.clone())
}

struct Look {
    terminal: String,
    asked: bool,
    given: bool,
}

fn looked(l: &Live) -> Option<Look> {
    Some(Look {
        terminal: followed(l)?,
        asked: l.summary_asked(),
        given: l.unanswered(),
    })
}

fn unfinished(items: &[Item]) -> bool {
    let last = items.iter().rev().find_map(|i| match &i.body {
        Body::You { aside: false, .. } => Some(true),
        Body::Agent { .. } if i.speaker.is_empty() => Some(false),
        Body::File(_) | Body::Ended { .. } => Some(false),
        _ => None,
    });
    last == Some(true)
}

impl Live {
    pub(super) fn turning(&self) -> bool {
        matches!(self.chat.turn.state.as_str(), "working" | "blocked")
    }

    pub(super) fn lost(&self) -> bool {
        self.chat.turn.state == "ended" && self.reach.lost == self.meta.terminal
    }

    pub(super) fn lose(&mut self, seq: u64) -> Vec<Change> {
        let terminal = &self.meta.terminal;
        if machine(terminal).is_some() && self.meta.room.is_empty() {
            self.reach.lost.clone_from(terminal);
        }
        self.chat.ended(now(), seq, lost(terminal))
    }

    pub(super) fn just_said(&self, line: &str) -> bool {
        let last = self.chat.items.last().map(|i| &i.body);
        matches!(last, Some(Body::Note { text }) if text == line)
    }

    pub(super) fn off(&self) -> bool {
        let turn = &self.chat.turn;
        turn.state == "blocked" && turn.note.as_deref() == Some(WAITS)
    }

    pub(super) fn back(&mut self) -> Option<Change> {
        if !self.off() {
            return None;
        }
        let turn = &mut self.chat.turn;
        (turn.state, turn.note) = std::mem::take(&mut self.reach.before);
        if turn.state.is_empty() {
            "working".clone_into(&mut turn.state);
        }
        Some(Change::State(turn.clone()))
    }

    fn cut_off(&self) -> bool {
        self.turning() || self.chat.turn.state.is_empty() && unfinished(&self.chat.items)
    }

    fn unsettled(&self) -> bool {
        let settling =
            self.reach.restarting || self.pending().is_some() || !self.sending.is_empty();
        !settling && (self.turning() || self.chat.turn.state.is_empty())
    }

    fn alive(&mut self, t: TerminalInfo) -> Vec<Change> {
        let r = t.reported.unwrap_or_default();
        let closed = self.chat.reported(&r.state, r.note);
        self.proof.untaken &= self.unproven();
        self.chat.turn.context = None;
        if let Some(s) = &t.session {
            self.chat.turn.apply_session(s);
        }
        closed
    }

    fn away(&mut self) -> Vec<Change> {
        if self.off() || self.reach.restarting || !self.cut_off() {
            return Vec::new();
        }
        let turn = &mut self.chat.turn;
        self.reach.before = (turn.state.clone(), turn.note.take());
        turn.report("blocked", Some(WAITS.to_owned()));
        let mut changes = vec![Change::State(turn.clone())];
        if !self.just_said(WAITS) {
            let text = WAITS.to_owned();
            let note = self.chat.push(now(), 0, Body::Note { text });
            changes.insert(0, Change::Item(note));
        }
        changes
    }

    fn gone(&mut self) -> Vec<Change> {
        if self.cut_off() {
            return self.lose(0);
        }
        if self.chat.turn.state.is_empty() {
            return self.chat.reported("done", None);
        }
        Vec::new()
    }
}

impl Hub {
    pub(super) fn reattach(&self) -> Result<Option<u64>, ShedError> {
        self.shed.hello()?;
        self.discard_kept();
        let mut since: Option<u64> = None;
        for live in self.all() {
            let Some(look) = looked(&lock(&live)) else {
                continue;
            };
            let terminal = &look.terminal;
            let got = self.shed.get(terminal);
            self.warm(&live).ok();
            match self.found(&live, &look, got) {
                Ok(Some(applied)) => since = Some(since.map_or(applied, |s| s.min(applied))),
                Ok(None) => {}
                Err(e) if machine(terminal).is_some() => {
                    cooee_core::note!("cooee: {terminal}: {e}");
                }
                Err(e) => return Err(e),
            }
        }
        Ok(since)
    }

    pub(super) fn look_again(&self) {
        for live in self.all() {
            let look = Some(lock(&live)).filter(|l| l.unsettled());
            let look = look.and_then(|l| looked(&l));
            let Some(look) = look.filter(|k| machine(&k.terminal).is_some()) else {
                continue;
            };
            let got = self.shed.get(&look.terminal);
            let l = lock(&live);
            let known = l.turning() && !l.off();
            if !l.unsettled() || known && got.as_ref().is_ok_and(super::terminal_alive) {
                continue;
            }
            drop(l);
            if let Err(e) = self.found(&live, &look, got) {
                cooee_core::note!("cooee: {}: {e}", look.terminal);
            }
        }
    }

    fn found(
        &self,
        live: &Mutex<Live>,
        look: &Look,
        got: Result<TerminalInfo, ShedError>,
    ) -> Result<Option<u64>, ShedError> {
        let terminal = look.terminal.as_str();
        let mut l = lock(live);
        if followed(&l).as_deref() != Some(terminal) {
            return Ok(None);
        }
        if let Err(e) = self.load(&mut l) {
            cooee_core::note!("cooee: {e}");
            return Ok(None);
        }
        if l.untold(&got) {
            return Ok((got.is_ok() || l.doubtful()).then_some(l.applied));
        }
        let there = machine(terminal).is_some();
        let (was, off) = (l.was.clone(), l.off());
        let told = got.as_ref().ok().map(|t| {
            let told = t.reported.as_ref().map(Told::reported);
            told.unwrap_or(Told::Nothing)
        });
        let (since, changes) = match got {
            Ok(t) if super::terminal_alive(&t) => (Some(l.applied), l.alive(t)),
            Err(e) if e.code() == Some(ErrorCode::NoLink) => (None, l.away()),
            Err(e) if e.code() != Some(ErrorCode::NoSuchTerminal) => return Err(e),
            _ if there => (None, l.gone()),
            Ok(_) => (None, l.chat.ended(now(), 0, STOPPED.to_owned())),
            Err(_) => {
                let text = "The agent is gone (shed restarted).".to_owned();
                (None, l.chat.ended(now(), 0, text))
            }
        };
        if since.is_some() && off {
            (l.stuck, l.moved) = (false, now());
            let turn = l.chat.turn.clone();
            l.emit(StreamEvent::State(turn));
        }
        let off = (l.off() && !off).then(|| WAITS.to_owned());
        let done = l.publish(self, changes).map_err(HubError::from);
        let why = l.failure(&was).or(off);
        let whose = l.whose_failure(self);
        let meta = l.meta.clone();
        let ended = l.chat.turn.state == "ended";
        let told = told.filter(|_| since.is_some());
        l.proof.given.take_if(|_| look.given && told.is_some());
        let unsaid = self.summing_again(&mut l, told, look.asked);
        let done = done.and(l.publish(self, unsaid).map_err(HubError::from));
        drop(l);
        let lost = self.over(&meta, ended, why.map(|why| (whose, why)));
        if let Err(e) = done.and(lost) {
            cooee_core::note!("cooee: {e}");
        }
        Ok(since)
    }

    pub(super) fn stopped(
        &self,
        live: &Mutex<Live>,
        terminal: &str,
        e: &ShedError,
    ) -> Result<bool, HubError> {
        let text = match e.code() {
            Some(ErrorCode::NoLink) => CUT.to_owned(),
            Some(ErrorCode::NoSuchTerminal) => lost(terminal),
            _ => return Ok(false),
        };
        let mut l = lock(live);
        if !l.turning() || l.reach.restarting || l.meta.terminal != terminal {
            return Ok(false);
        }
        let was = l.was.clone();
        let changes = l.chat.ended(now(), 0, text);
        l.publish(self, changes)?;
        let (meta, why) = (l.meta.clone(), l.failure(&was));
        let whose = l.whose_failure(self);
        drop(l);
        self.discard(terminal);
        self.over(&meta, true, why.map(|why| (whose, why)))?;
        Ok(true)
    }

    fn over(
        &self,
        meta: &Thread,
        ended: bool,
        why: Option<(Whose, String)>,
    ) -> Result<(), HubError> {
        if ended {
            self.unask(meta);
        }
        match why {
            Some((whose, why)) if !meta.room.is_empty() => {
                self.told(meta, whose, Word::Failed(why))
            }
            _ => Ok(()),
        }
    }

    pub(super) fn unask(&self, meta: &Thread) {
        if !meta.asked_by.is_empty() {
            let key = format!("{}>{}", meta.asked_by, meta.profile);
            lock(&self.areas.ask.asks).remove(&key);
        }
        self.no_summary(&meta.id);
    }
}
