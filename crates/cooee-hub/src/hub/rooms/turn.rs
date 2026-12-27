use std::{fs, sync::Mutex};

use cooee_core::{
    Body, Calls as _, Failure, Item, RoomTurn, Thread, Turn,
    agents::{self, Agent},
    api::StreamEvent,
    shed_proto::ErrorCode,
};

use super::{Giving, PASS, TURNS, WIND_DOWN, display, refused, stop};
use crate::hub::{Hub, HubError, Recipe, Upload, live::Live, lock, send::given, terminal_alive};

struct Brief {
    persona: String,
    session: String,
    me: String,
    others: String,
    prompt: String,
    files: Vec<Upload>,
    heard: u64,
}

fn unheard<'a>(
    items: &'a [Item],
    heard: u64,
    persona: &'a str,
) -> impl Iterator<Item = (&'a Item, &'a str, &'a [String])> {
    items
        .iter()
        .filter(move |i| i.id > heard && i.speaker != persona)
        .filter_map(|i| match &i.body {
            Body::You { text, files, .. } => Some((i, text.as_str(), files.as_slice())),
            Body::Agent { text, .. } => Some((i, text.as_str(), [].as_slice())),
            _ => None,
        })
}

fn shown(stored: &str) -> &str {
    stored.splitn(3, '-').last().unwrap_or_default()
}

fn line(names: &[Agent], (item, text, files): (&Item, &str, &[String])) -> String {
    let who = display(names, &item.speaker);
    if files.is_empty() {
        return format!("[{who}]: {text}");
    }
    let files: Vec<&str> = files.iter().map(|f| shown(f)).collect();
    format!("[{who}]: {text}\n(attached: {})", files.join(", "))
}

fn unstarted(e: &HubError) -> String {
    let turn = Turn {
        state: "unconnected".to_owned(),
        note: Some(e.to_string()),
        ..Turn::default()
    };
    Failure::of(&turn, &[]).map_or_default(|f| f.why)
}

impl Hub {
    pub(in crate::hub) fn take_turn(&self, room: &str) -> Result<(), HubError> {
        let live = self.live(room)?;
        let Some(mut b) = self.brief(&live)? else {
            return Ok(());
        };
        let random_id = format!("{room}-{}-{}", b.persona, b.heard);
        let persona = b.persona.clone();
        let turn = (persona.as_str(), b.heard);
        let given = (!b.session.is_empty()).then(|| {
            let sent = self.send(&b.session, &b.prompt, &random_id, &b.files, None);
            self.accepted(&b.session, &random_id, sent.map(drop))
        });
        let stopped = match given {
            None => false,
            Some(Ok(())) => return self.started(room, turn, Ok(b.session)),
            Some(Err(HubError::Shed(e))) if e.code() == Some(ErrorCode::NoSuchTerminal) => false,
            Some(Err(HubError::Shed(_) | HubError::Refused(_)))
                if self.agent_stopped(&b.session) =>
            {
                true
            }
            Some(Err(e)) => return self.started(room, turn, Err(e)),
        };
        if !lock(&live).give_anew() {
            let why = refused("stopped before a new agent started");
            return self.started(room, turn, Err(why));
        }
        let settled = self.settle_missed(&live, &mut b);
        let started = settled.and_then(|()| self.start_fresh(room, &b, &random_id));
        let replaced = stopped && started.is_ok();
        let done = self.started(room, turn, started);
        if replaced {
            self.leave(&b.session);
        }
        done
    }

    fn start_fresh(&self, room: &str, b: &Brief, random_id: &str) -> Result<String, HubError> {
        let intro = format!(
            "You are {}, a member of a room with the owner and {}. Write @ and a member's name to give \
             them the next turn. Reply exactly {PASS} when you have nothing to add.\n\n{}",
            b.me, b.others, b.prompt
        );
        let first = (intro.as_str(), random_id, b.files.as_slice());
        self.seat(&b.persona, first, |r| room.clone_into(&mut r.room))
    }

    fn settle_missed(&self, live: &Mutex<Live>, b: &mut Brief) -> Result<(), HubError> {
        let before = lock(live).sure.before(&b.persona, &b.session);
        let session = Some(&b.session).filter(|s| !s.is_empty());
        let Some(heard) = session.and_then(|s| self.missed(s, before)) else {
            return Ok(());
        };
        let mut l = lock(live);
        let mut seats = l.meta.members.iter_mut();
        let Some(m) = seats.find(|m| m.persona == b.persona && m.session == b.session) else {
            return Ok(());
        };
        m.heard = m.heard.min(heard);
        let since = m.heard;
        self.save(&l)?;
        (b.prompt, b.files) = self.unheard_by(&l, &b.persona, (since, b.heard));
        Ok(())
    }

    fn unheard_by(
        &self,
        l: &Live,
        persona: &str,
        (since, to): (u64, u64),
    ) -> (String, Vec<Upload>) {
        let names = agents::list(self.config_dir(), &self.data);
        let said = unheard(&l.chat.items, since, persona);
        let said: Vec<_> = said.filter(|(i, ..)| i.id <= to).collect();
        let lines: Vec<String> = said.iter().map(|s| line(&names, *s)).collect();
        let files = said.iter().flat_map(|(_, _, files)| *files);
        let files = files.filter_map(|f| self.room_file(&l.meta.id, f));
        let mut prompt = lines.join("\n\n");
        if usize::from(l.meta.taken) >= TURNS {
            prompt = format!("{prompt}\n\n{WIND_DOWN}");
        }
        (prompt, files.collect())
    }

    fn agent_stopped(&self, session: &str) -> bool {
        let terminal = self.thread(session).map(|(t, _)| t.terminal);
        let listed = terminal.ok().and_then(|t| self.shed.get(&t).ok());
        listed.is_some_and(|t| !terminal_alive(&t))
    }

    pub(in crate::hub) fn leave(&self, session: &str) {
        if let Err(e) = self.close(session) {
            cooee_core::note!("cooee: {session}: {e}");
        }
    }

    fn brief(&self, live: &Mutex<Live>) -> Result<Option<Brief>, HubError> {
        let mut l = lock(live);
        let Some(turn) = l.meta.round.first().cloned() else {
            if l.meta.taken > 0 {
                l.meta.taken = 0;
                self.save(&l)?;
                l.emit(stop("done"));
            }
            return Ok(None);
        };
        let (persona, reason) = (turn.member, turn.reason);
        l.meta.taken = l.meta.taken.saturating_add(1);
        l.doing.clear();
        l.emit(StreamEvent::RoomTurn(RoomTurn::new(
            persona.clone(),
            reason,
        )));
        self.save(&l)?;
        let names = agents::list(self.config_dir(), &self.data);
        let seat = l.meta.members.iter().find(|m| m.persona == persona);
        let seat = seat.ok_or_else(|| refused(format!("{persona} left")))?;
        let others = l.meta.members.iter().filter(|m| m.persona != persona);
        let others: Vec<String> = others.map(|m| display(&names, &m.persona)).collect();
        let heard = l.chat.items.last().map_or(0, |i| i.id);
        let (prompt, files) = self.unheard_by(&l, &persona, (seat.heard, heard));
        let brief = Brief {
            me: display(&names, &persona),
            session: seat.session.clone(),
            others: others.join(", "),
            files,
            heard,
            prompt,
            persona,
        };
        l.waiting = false;
        l.giving = Some(Giving {
            persona: brief.persona.clone(),
            turn: brief.heard,
            session: brief.session.clone(),
            ..Giving::default()
        });
        Ok(Some(brief))
    }

    fn room_file(&self, room: &str, stored: &str) -> Option<Upload> {
        let path = self.files.join(room).join(stored);
        let read = fs::read(&path);
        let read = read.inspect_err(|e| cooee_core::note!("cooee: {}: {e}", path.display()));
        Some(Upload {
            name: shown(stored).to_owned(),
            data: read.ok()?,
        })
    }

    pub(in crate::hub) fn started(
        &self,
        room: &str,
        (persona, heard): (&str, u64),
        started: Result<String, HubError>,
    ) -> Result<(), HubError> {
        let live = self.live(room)?;
        let mut guard = lock(&live);
        let l = &mut *guard;
        let giving = l.giving.take().unwrap_or_default();
        let mut seats = l.meta.members.iter_mut();
        let seat = seats.find(|m| m.persona == persona && !giving.left);
        let (saved, seated) = match (seat, &started) {
            (None, Ok(session)) => {
                drop(guard);
                return self.close(session);
            }
            (Some(m), Ok(session)) => {
                l.sure.seat(persona, session, m.heard);
                m.session.clone_from(session);
                m.heard = m.heard.max(heard);
                let seated = m.session.clone();
                (self.save(l), seated)
            }
            (seat, Err(_)) => (Ok(()), seat.map_or_default(|m| m.session.clone())),
        };
        let mut said = giving.said.into_iter();
        let word = said.find(|(from, whose, _)| *from == seated && whose.is(heard));
        let heard = match (word, &started) {
            (_, Err(e)) if giving.stopped => {
                cooee_core::note!("cooee: room {room}: {persona} was stopped: {e}");
                Ok(())
            }
            (Some((.., word)), _) => self.hear(l, persona, word),
            (None, Err(e)) => self.failed(l, persona, &unstarted(e)),
            (None, Ok(_)) => Ok(()),
        };
        drop(guard);
        let cancelled = match started {
            Ok(session) if giving.stopped => self.cancel(&session),
            _ => Ok(()),
        };
        let doubts = giving.doubts.iter();
        let doubted = doubts.map(|(member, tried)| self.unheard(member, *tried));
        let doubted = doubted.fold(Ok(()), Result::and);
        saved?;
        heard.and(cancelled).and(doubted)
    }

    pub(in crate::hub) fn unheard(
        &self,
        member: &Thread,
        tried: Option<u64>,
    ) -> Result<(), HubError> {
        let (session, live) = (self.live(&member.id)?, self.live(&member.room)?);
        let session = lock(&session);
        let (given, newer) = (given(&session), session.unproven_after(tried));
        let mut l = lock(&live);
        drop(session);
        if tried.is_some_and(|t| given >= Some(t)) {
            return Ok(());
        }
        if let Some(g) = &mut l.giving {
            g.doubts.push((member.clone(), tried));
            return Ok(());
        }
        let before = l.sure.before(&member.profile, &member.id);
        let mut members = l.meta.members.iter_mut();
        let seat = members.find(|m| m.session == member.id);
        if seat.is_some() && newer {
            return Ok(());
        }
        let mut failed = Ok(());
        if let Some(m) = seat {
            m.heard = given.unwrap_or(before);
            if given.is_none() {
                m.session.clear();
            }
            self.save(&l)?;
            let why = "The message may not have reached it.";
            failed = self.failed(&mut l, &member.profile, why);
        }
        drop(l);
        if given.is_none() {
            self.close(&member.id)?;
        }
        failed
    }

    pub(in crate::hub) fn seat(
        &self,
        persona: &str,
        first: (&str, &str, &[Upload]),
        seat: impl FnOnce(&mut Recipe),
    ) -> Result<String, HubError> {
        let starter = self
            .areas
            .rooms
            .starter
            .get()
            .ok_or_else(|| refused("no starter"))?;
        let (agent, folder, mut recipe) = starter(self, persona)?;
        seat(&mut recipe);
        self.place(&folder)
            .and_then(|folder| self.start_in(&agent, &folder, first, &recipe))
    }
}
