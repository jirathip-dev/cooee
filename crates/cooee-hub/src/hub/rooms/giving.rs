use std::{collections::HashMap, sync::Mutex};

use cooee_core::{Body, Member, RoomTurn, Thread};

use super::{Whose, refused};
use crate::hub::{Hub, HubError, live::Live, lock, send::turn_of};

pub(in crate::hub) enum Word {
    Reply(Box<Body>),
    Failed(String),
}

#[derive(Default)]
pub(in crate::hub) struct Giving {
    pub(super) persona: String,
    pub(super) turn: u64,
    pub(super) session: String,
    pub(super) stopped: bool,
    pub(super) left: bool,
    pub(super) said: Vec<(String, Whose, Word)>,
    pub(super) doubts: Vec<(Thread, Option<u64>)>,
}

#[derive(Default)]
pub(in crate::hub) struct Sure(HashMap<String, (String, u64)>);

impl Sure {
    pub(super) fn seat(&mut self, persona: &str, session: &str, heard: u64) {
        let seated = self.0.get(persona).is_some_and(|(s, _)| s == session);
        if !seated {
            self.0
                .insert(persona.to_owned(), (session.to_owned(), heard));
        }
    }

    pub(super) fn before(&self, persona: &str, session: &str) -> u64 {
        let seat = self.0.get(persona).filter(|(s, _)| s == session);
        seat.map_or(0, |(_, heard)| *heard)
    }
}

impl Live {
    pub(super) fn has_turn(&self, persona: &str) -> bool {
        let first = self.meta.round.first();
        first.is_some_and(|t| t.member == persona) && !self.waiting
    }

    pub(in crate::hub) fn taking(&self) -> Option<RoomTurn> {
        self.meta.round.first().map(|t| RoomTurn {
            doing: self.doing.clone(),
            ..t.clone()
        })
    }

    fn giving_to(&self, persona: &str) -> Option<&Giving> {
        self.giving.as_ref().filter(|g| g.persona == persona)
    }

    fn seat_of(&self, persona: &str) -> Option<&Member> {
        self.meta.members.iter().find(|m| m.persona == persona)
    }

    pub(super) fn replaced(&self, member: &Thread) -> bool {
        match self.giving_to(&member.profile) {
            Some(g) => g.left || g.session != member.id,
            None => !self.meta.members.iter().any(|m| m.session == member.id),
        }
    }

    pub(super) fn heeds(&self, member: &Thread, whose: Whose) -> bool {
        let giving = self.giving_to(&member.profile).map(|g| g.turn);
        let turn = giving.or_else(|| self.seat_of(&member.profile).map(|m| m.heard));
        !self.replaced(member) && turn.is_some_and(|t| whose.is(t))
    }

    pub(super) fn taken_by(&self, member: &Thread, whose: Whose) -> bool {
        self.has_turn(&member.profile) && self.heeds(member, whose)
    }

    fn wants(&self, member: &Thread, turn: u64) -> bool {
        let first = self.meta.round.first();
        let next = first.is_some_and(|t| t.member == member.profile);
        let giving = self.giving_to(&member.profile);
        let giving = giving.is_some_and(|g| g.turn == turn && !g.stopped);
        next && giving && self.seat_of(&member.profile).is_some() && !self.replaced(member)
    }

    pub(super) fn give_anew(&mut self) -> bool {
        self.giving.as_mut().is_none_or(|g| {
            if !g.stopped {
                g.session.clear();
                g.said.clear();
            }
            !g.stopped
        })
    }

    pub(super) fn stop_giving(&mut self) -> bool {
        let Some(g) = &mut self.giving else {
            return false;
        };
        g.stopped = true;
        let mut seats = self.meta.members.iter();
        let seat = seats.find(|m| m.persona == g.persona);
        seat.is_some_and(|m| m.session != g.session)
    }

    pub(super) fn leave_giving(&mut self, persona: &str) {
        if let Some(g) = self.giving.as_mut().filter(|g| g.persona == persona) {
            (g.stopped, g.left) = (true, true);
        }
    }
}

impl Hub {
    pub(in crate::hub) fn accepted(
        &self,
        session: &str,
        random_id: &str,
        sent: Result<(), HubError>,
    ) -> Result<(), HubError> {
        let took = || {
            let live = self.live(session);
            live.is_ok_and(|l| Self::sent(&lock(&l), random_id).is_some())
        };
        match sent {
            Err(HubError::Unsure(_)) => Ok(()),
            Err(e) if took() => {
                cooee_core::note!("cooee: {session}: {e}");
                Ok(())
            }
            sent => sent,
        }
    }

    pub(in crate::hub) fn still_wanted(
        &self,
        member: &Mutex<Live>,
        random_id: &str,
        (terminal, from_idle): (&str, bool),
    ) -> Result<(), HubError> {
        let given = {
            let l = lock(member);
            turn_of(&l, random_id).map(|turn| (l.meta.clone(), turn))
        };
        let Some((meta, turn)) = given.filter(|(m, _)| !m.room.is_empty()) else {
            return Ok(());
        };
        if lock(&*self.live(&meta.room)?).wants(&meta, turn) {
            return Ok(());
        }
        if from_idle {
            self.idle_again(terminal);
        }
        Err(refused("the turn was stopped"))
    }

    pub(in crate::hub) fn pending_seat(&self, room: &str, persona: &str, session: &str) {
        let room = Some(room).filter(|r| !r.is_empty());
        let Some(live) = room.and_then(|r| self.live(r).ok()) else {
            return;
        };
        let mut l = lock(&live);
        if let Some(g) = l.giving.as_mut().filter(|g| g.persona == persona) {
            session.clone_into(&mut g.session);
        }
    }

    pub(in crate::hub) fn told(
        &self,
        member: &Thread,
        whose: Whose,
        word: Word,
    ) -> Result<(), HubError> {
        let live = self.live(&member.room)?;
        let mut l = lock(&live);
        if l.replaced(member) {
            return Ok(());
        }
        if let Some(g) = &mut l.giving {
            g.said.push((member.id.clone(), whose, word));
            return Ok(());
        }
        if !l.heeds(member, whose) {
            return Ok(());
        }
        self.hear(&mut l, &member.profile, word)
    }

    pub(super) fn hear(&self, l: &mut Live, persona: &str, word: Word) -> Result<(), HubError> {
        match word {
            Word::Reply(body) => self.replied(l, persona, Some(*body)),
            Word::Failed(why) => self.failed(l, persona, &why),
        }
    }
}
