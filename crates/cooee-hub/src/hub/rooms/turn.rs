use std::{fs, sync::Mutex};

use cooee_core::{
    Body, Failure, Item, RoomTurn, Thread, Turn,
    agents::{self, Agent},
    api::StreamEvent,
    shed_proto::ErrorCode,
};

use super::{PASS, TURNS, WIND_DOWN, display, refused, stop};
use crate::hub::{Hub, HubError, Recipe, Upload, live::Live, lock};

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

impl Hub {
    pub(in crate::hub) fn take_turn(&self, room: &str) -> Result<(), HubError> {
        let live = self.live(room)?;
        let Some(b) = self.brief(&live)? else {
            return Ok(());
        };
        let random_id = format!("{room}-{}-{}", b.persona, b.heard);
        let start_fresh = || {
            let intro = format!(
                "You are {}, a member of a room with the owner and {}. Write @ and a member's name to give \
                 them the next turn. Reply exactly {PASS} when you have nothing to add.\n\n{}",
                b.me, b.others, b.prompt
            );
            let first = (intro.as_str(), random_id.as_str(), b.files.as_slice());
            self.seat(&b.persona, first, |r| room.clone_into(&mut r.room))
        };
        let started = if b.session.is_empty() {
            start_fresh()
        } else {
            match self.send(&b.session, &b.prompt, &random_id, &b.files, None) {
                Err(HubError::Shed(e)) if e.code() == Some(ErrorCode::NoSuchTerminal) => {
                    start_fresh()
                }
                Err(HubError::Unsure(_)) => Ok(b.session.clone()),
                reply => reply.map(|_| b.session.clone()),
            }
        };
        self.started(room, (&b.persona, b.heard), started)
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
        let said: Vec<_> = unheard(&l.chat.items, seat.heard, &persona).collect();
        let lines: Vec<String> = said.iter().map(|s| line(&names, *s)).collect();
        let files = said.iter().flat_map(|(_, _, files)| *files);
        let files = files.filter_map(|f| self.room_file(&l.meta.id, f));
        let mut prompt = lines.join("\n\n");
        if usize::from(l.meta.taken) >= TURNS {
            prompt = format!("{prompt}\n\n{WIND_DOWN}");
        }
        Ok(Some(Brief {
            me: display(&names, &persona),
            session: seat.session.clone(),
            others: others.join(", "),
            files: files.collect(),
            heard: l.chat.items.last().map_or(0, |i| i.id),
            prompt,
            persona,
        }))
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
        let mut l = lock(&live);
        let stopped = std::mem::take(&mut l.stopped_starting);
        match started {
            Ok(session) => {
                let seat = l.meta.members.iter_mut().find(|m| m.persona == persona);
                let Some(m) = seat else {
                    drop(l);
                    return self.close(&session);
                };
                m.session.clone_from(&session);
                m.heard = m.heard.max(heard);
                self.save(&l)?;
                drop(l);
                if stopped {
                    self.cancel(&session)
                } else {
                    Ok(())
                }
            }
            Err(e) => {
                drop(l);
                let turn = Turn {
                    state: "unconnected".to_owned(),
                    note: Some(e.to_string()),
                    ..Turn::default()
                };
                let why = Failure::of(&turn, &[]).map(|f| f.why);
                self.failed(room, persona, &why.unwrap_or_default())
            }
        }
    }

    pub(in crate::hub) fn unheard(
        &self,
        member: &Thread,
        given: Option<u64>,
    ) -> Result<(), HubError> {
        let (room, persona) = (&member.room, &member.profile);
        let live = self.live(room)?;
        let mut l = lock(&live);
        let mut members = l.meta.members.iter_mut();
        if let Some(m) = members.find(|m| m.session == member.id) {
            m.heard = given.unwrap_or_default();
            if given.is_none() {
                m.session.clear();
            }
            self.save(&l)?;
        }
        drop(l);
        let closed = if given.is_none() {
            self.close(&member.id)
        } else {
            Ok(())
        };
        self.failed(room, persona, "The message may not have reached it.")?;
        closed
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
