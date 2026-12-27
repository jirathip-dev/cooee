use cooee_core::{Given, Thread, Unanswered, shed_proto::EventKind};

use crate::hub::{Hub, live::Live, send::turn_in};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::hub) enum Whose {
    Unknown,
    Turn(u64),
    Other,
}

impl Whose {
    pub(super) fn is(self, turn: u64) -> bool {
        match self {
            Self::Unknown => true,
            Self::Turn(t) => t == turn,
            Self::Other => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::hub) enum Ends {
    Reply,
    Cancelled,
    Done,
    Failed,
    Nothing,
}

impl Ends {
    pub(in crate::hub) fn of(kind: &EventKind) -> Self {
        match kind {
            EventKind::Reply { stop_reason, .. } if stop_reason == "cancelled" => Self::Cancelled,
            EventKind::Reply { .. } => Self::Reply,
            EventKind::State(r) => match r.state.as_str() {
                "done" | "idle" | "hibernated" => Self::Done,
                "error" | "rate-limited" | "limited" => Self::Failed,
                _ => Self::Nothing,
            },
            _ => Self::Nothing,
        }
    }
}

fn whose_of(member: &Thread, random_id: &str) -> Whose {
    turn_in(member, random_id).map_or(Whose::Other, Whose::Turn)
}

struct Sent {
    given: Given,
    whose: Whose,
}

impl Sent {
    fn unseen(prompt: &str) -> Self {
        let given = Given {
            prompt: prompt.to_owned(),
            begun: true,
            ..Given::default()
        };
        Self {
            given,
            whose: Whose::Unknown,
        }
    }
}

#[derive(Default)]
pub(in crate::hub) struct Turns {
    sent: Vec<Sent>,
    replied: Option<Whose>,
    known: bool,
    counted: u64,
}

impl Turns {
    pub(in crate::hub) fn kept(member: &Thread) -> Self {
        let kept = &member.unanswered;
        let sent = kept.given.iter().map(|given| Sent {
            whose: if given.random_id.is_empty() {
                Whose::Unknown
            } else {
                whose_of(member, &given.random_id)
            },
            given: given.clone(),
        });
        Self {
            sent: sent.collect(),
            replied: None,
            known: !kept.given.is_empty(),
            counted: kept.seq,
        }
    }

    fn give(&mut self, id: &str, prompt: &str, whose: Whose, turning: bool) {
        self.sent
            .retain(|s| s.given.random_id != id || s.given.begun);
        if !turning {
            self.done();
        } else if !self.known {
            self.sent.push(Sent::unseen(""));
        }
        self.known = true;
        let given = Given {
            random_id: id.to_owned(),
            prompt: prompt.to_owned(),
            ..Given::default()
        };
        self.sent.push(Sent { given, whose });
    }

    fn sure(&mut self, id: &str) {
        let mut given = self.sent.iter_mut().map(|s| &mut s.given);
        if let Some(given) = given.find(|g| g.random_id == id) {
            given.sure = true;
        }
    }

    fn refused(&mut self, id: &str) {
        self.sent.retain(|s| s.given.random_id != id);
    }

    fn next_up(&self, mine: impl Fn(&Given) -> bool) -> Option<usize> {
        let waits = |s: &Sent| !s.given.begun && mine(&s.given);
        let sure = self.sent.iter().position(|s| s.given.sure && waits(s));
        sure.or_else(|| self.sent.iter().rposition(waits))
    }

    fn at(&self) -> Option<usize> {
        let begun = self.sent.iter().position(|s| s.given.begun);
        begun.or_else(|| self.next_up(|_| true))
    }

    fn began(&mut self, prompt: &str) -> Option<String> {
        (self.known, self.replied) = (true, None);
        let at = self.next_up(|g| g.prompt == prompt);
        let Some(sent) = at.and_then(|at| self.sent.get_mut(at)) else {
            self.sent.push(Sent::unseen(prompt));
            return None;
        };
        sent.given.begun = true;
        Some(sent.given.random_id.clone())
    }

    fn done(&mut self) {
        self.sent.retain(|s| !s.given.begun);
        self.replied = None;
    }

    fn replied(&mut self) -> Whose {
        let Some(at) = self.at() else {
            return self.nobodys();
        };
        let whose = self.sent.drain(..=at).next_back().map(|s| s.whose);
        let whose = self.latest(&[whose.unwrap_or(Whose::Other)]);
        self.replied = Some(whose);
        whose
    }

    fn cancelled(&mut self) -> Whose {
        let twin = self.at().and_then(|at| {
            let (before, rest) = self.sent.split_at_mut(at);
            let now = &mut rest.first_mut()?.given;
            let same = |s: &&Sent| !s.given.begun && s.given.prompt == now.prompt;
            let whose = before.iter().find(same)?.whose;
            (now.begun, now.sure) = (false, false);
            Some((at, whose))
        });
        let Some((at, whose)) = twin else {
            return self.replied();
        };
        self.sent.drain(..at);
        self.replied = Some(whose);
        whose
    }

    fn failed(&mut self) -> Whose {
        let mut over: Vec<Whose> = self.replied.take().into_iter().collect();
        let begun = self.sent.iter().rposition(|s| s.given.begun);
        let next = || self.next_up(|_| over.is_empty());
        let upto = begun.or_else(next).map_or(0, |at| at + 1);
        over.extend(self.sent.drain(..upto).map(|s| s.whose));
        self.latest(&over)
    }

    fn gone(&mut self) -> Whose {
        let whose = self.last();
        self.sent.clear();
        self.replied = None;
        whose
    }

    fn last(&self) -> Whose {
        let sent = self.sent.iter().map(|s| s.whose);
        let all: Vec<Whose> = self.replied.into_iter().chain(sent).collect();
        self.latest(&all)
    }

    pub(in crate::hub) fn running(&self) -> Whose {
        let whose = |at: usize| self.sent.get(at).map(|s| s.whose);
        let begun = self.sent.iter().position(|s| s.given.begun);
        let next = || self.next_up(|_| true).and_then(whose);
        let whose = begun.and_then(whose).or(self.replied).or_else(next);
        whose.map_or_else(|| self.nobodys(), |w| self.latest(&[w]))
    }

    fn nobodys(&self) -> Whose {
        if self.known {
            Whose::Other
        } else {
            Whose::Unknown
        }
    }

    fn latest(&self, over: &[Whose]) -> Whose {
        let turn = |w: &Whose| match w {
            Whose::Turn(t) => Some(*t),
            _ => None,
        };
        if let Some(t) = over.iter().filter_map(turn).max() {
            return Whose::Turn(t);
        }
        let given = self.sent.iter().any(|s| turn(&s.whose).is_some());
        match over {
            [] => self.nobodys(),
            over if over.contains(&Whose::Unknown) && !given => Whose::Unknown,
            _ => Whose::Other,
        }
    }
}

impl Live {
    fn count<T>(&mut self, hub: &Hub, change: impl FnOnce(&mut Turns) -> T) -> T {
        let out = change(&mut self.turns);
        let given = self.turns.sent.iter().map(|s| &s.given);
        if !given.clone().eq(&self.meta.unanswered.given) {
            self.meta.unanswered = Unanswered {
                seq: self.applied,
                given: given.cloned().collect(),
            };
            if let Err(e) = hub.save(self) {
                cooee_core::note!("cooee: {}: {e}", self.meta.id);
            }
        }
        out
    }

    pub(in crate::hub) fn turn_given(&mut self, hub: &Hub, random_id: &str, prompt: &str) {
        if self.meta.room.is_empty() {
            return;
        }
        let whose = whose_of(&self.meta, random_id);
        let turning = self.turning();
        self.count(hub, |t| t.give(random_id, prompt, whose, turning));
    }

    pub(in crate::hub) fn turn_sure(&mut self, hub: &Hub, random_id: &str) {
        self.count(hub, |t| t.sure(random_id));
    }

    pub(in crate::hub) fn turn_began(&mut self, hub: &Hub, prompt: &str) -> Option<String> {
        if self.meta.room.is_empty() || self.applied <= self.turns.counted {
            return None;
        }
        self.count(hub, |t| t.began(prompt))
    }

    pub(in crate::hub) fn turn_refused(&mut self, hub: &Hub, random_id: &str) {
        self.count(hub, |t| t.refused(random_id));
    }

    pub(in crate::hub) fn speaks(
        &mut self,
        hub: &Hub,
        (ends, was): (Ends, &str),
        speaks: bool,
    ) -> Option<(Thread, Whose)> {
        if self.meta.room.is_empty() {
            return None;
        }
        let gone = was != "ended" && self.chat.turn.state == "ended";
        let whose = if self.applied <= self.turns.counted {
            Whose::Other
        } else {
            self.count(hub, |t| match ends {
                Ends::Reply => t.replied(),
                Ends::Cancelled => t.cancelled(),
                Ends::Failed => t.failed(),
                _ if gone => t.gone(),
                Ends::Done => {
                    t.done();
                    Whose::Other
                }
                Ends::Nothing => t.running(),
            })
        };
        speaks.then(|| (self.meta.clone(), whose))
    }

    pub(in crate::hub) fn whose_failure(&mut self, hub: &Hub) -> Whose {
        let state = self.chat.turn.state.clone();
        self.count(hub, |t| match state.as_str() {
            "ended" => t.gone(),
            "error" | "limited" => t.failed(),
            _ => t.last(),
        })
    }
}
