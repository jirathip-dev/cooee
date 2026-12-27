use std::{
    collections::hash_map::Entry,
    sync::{
        Arc, Mutex,
        mpsc::{self, RecvTimeoutError},
    },
    time::Duration,
};

use cooee_core::Change;

use super::{
    over::{Leaves, Over},
    told::Told,
};
use crate::hub::{Hub, HubError, ask::Waiter, live::Live, lock, now};

const SUMMARY_WAIT: Duration = Duration::from_secs(180);
pub(super) const ASK: &str = "This chat is about to continue in a fresh session. Write a short summary of what matters to carry on: open tasks, decisions made, and the names and facts the owner gave. Reply with the summary only.";

#[derive(Default, PartialEq, Eq)]
pub(in crate::hub) enum Refresh {
    #[default]
    No,
    Open,
    Asked,
    Overtaken,
}

impl Refresh {
    pub(in crate::hub) fn open(&self) -> bool {
        matches!(self, Self::Open | Self::Asked)
    }
}

impl Live {
    pub(in crate::hub) fn summary_asked(&self) -> bool {
        match self.reach.refresh {
            Refresh::Asked => true,
            Refresh::Open => self.turning(),
            Refresh::No | Refresh::Overtaken => false,
        }
    }
}

pub(in crate::hub) struct Summary {
    pub(super) tx: mpsc::Sender<String>,
    taken: bool,
    pub(super) said: Option<String>,
    pub(super) over: Option<Over>,
}

type To = (String, String, bool);

pub(super) fn key(id: &str) -> String {
    format!("fresh>{id}")
}

pub(super) fn went_on() -> HubError {
    HubError::Refused("a message went to the old session".to_owned())
}

fn unanswered() -> HubError {
    HubError::Refused("the turn ended without a summary".to_owned())
}

fn asked(l: &mut Live) {
    if l.reach.refresh == Refresh::Open {
        l.reach.refresh = Refresh::Asked;
    }
}

impl Hub {
    pub(crate) fn summarize(&self, id: &str) -> Result<String, HubError> {
        let live = self.live(id)?;
        let asking = Arc::clone(&lock(&live).reach.asking);
        let alone = lock(&asking);
        let (rx, to) = self.reserve(&live)?;
        let given = self.ask_summary(&live, to);
        drop(alone);
        let got = given.and_then(|()| {
            asked(&mut lock(&live));
            rx.recv_timeout(SUMMARY_WAIT).map_err(|e| match e {
                RecvTimeoutError::Timeout => HubError::Refused("no summary in time".to_owned()),
                RecvTimeoutError::Disconnected => unanswered(),
            })
        });
        self.no_summary(id);
        let mut l = lock(&live);
        let got = got.and_then(|summary| match l.reach.refresh {
            Refresh::Overtaken => Err(went_on()),
            _ => Ok(summary),
        });
        if got.is_err() {
            l.reach.refresh = Refresh::No;
        }
        got
    }

    fn reserve(&self, live: &Mutex<Live>) -> Result<(mpsc::Receiver<String>, To), HubError> {
        let mut l = lock(live);
        if !self.due(&l) {
            let why = "the chat is not due a fresh start now";
            return Err(HubError::Refused(why.to_owned()));
        }
        let (tx, rx) = mpsc::channel();
        l.reach.refresh = Refresh::Open;
        l.reach.leaves = Leaves::Nothing;
        let summary = Summary {
            tx,
            taken: false,
            said: None,
            over: None,
        };
        let key = key(&l.meta.id);
        lock(&self.areas.ask.asks).insert(key, Waiter::Summary(summary));
        let from_idle = l.was_idle();
        let was = l.chat.turn.state.clone();
        Ok((rx, (l.meta.terminal.clone(), was, from_idle)))
    }

    fn ask_summary(
        &self,
        live: &Mutex<Live>,
        (terminal, was, from_idle): To,
    ) -> Result<(), HubError> {
        let still = || self.still_asked(live, &terminal);
        let ask = (ASK, std::iter::empty());
        self.prompt(&terminal, (&was, from_idle), ask, still)
            .inspect_err(|e| {
                if from_idle && matches!(e, HubError::Unsure(_)) {
                    self.idle_again(&terminal);
                }
            })
    }

    fn still_asked(&self, live: &Mutex<Live>, terminal: &str) -> Result<(), HubError> {
        let l = lock(live);
        if self.has_summary(&l) {
            return Ok(());
        }
        let why = match l.reach.refresh {
            Refresh::Overtaken => went_on(),
            _ => unanswered(),
        };
        let idle = l.proof.untaken;
        drop(l);
        if idle {
            self.idle_again(terminal);
        }
        Err(why)
    }

    pub(in crate::hub) fn hand_over(
        &self,
        live: &Mutex<Live>,
        random_id: &str,
    ) -> Result<(), HubError> {
        let asking = {
            let mut l = lock(live);
            if !l.sending.iter().any(|r| r == random_id) {
                l.not_yours()?;
                l.sending.push(random_id.to_owned());
            }
            self.overtaken(&mut l);
            Arc::clone(&l.reach.asking)
        };
        drop(lock(&asking));
        Ok(())
    }

    pub(in crate::hub) fn overtaken(&self, l: &mut Live) {
        let changes = self.overtake(l);
        if let Err(e) = l.publish(self, changes) {
            cooee_core::note!("cooee: {e}");
        }
    }

    pub(in crate::hub) fn overtake(&self, l: &mut Live) -> Vec<Change> {
        if !l.reach.refresh.open() {
            return Vec::new();
        }
        let asked = std::mem::replace(&mut l.reach.refresh, Refresh::Overtaken) == Refresh::Asked;
        let waiter = lock(&self.areas.ask.asks).remove(&key(&l.meta.id));
        let over = matches!(waiter, Some(Waiter::Summary(s)) if s.over.is_some());
        l.reach.leaves = match (over, asked && l.turning()) {
            (true, _) => Leaves::Over,
            (false, true) => Leaves::Going,
            (false, false) => Leaves::Nothing,
        };
        if over || !l.turning() {
            return l.chat.unsaid(now());
        }
        Vec::new()
    }

    pub(in crate::hub) fn summing(&self, l: &mut Live, was: &str, told: Told) -> Vec<Change> {
        l.proof.given.take_if(|_| told.begun());
        let left = l.left_over(&told);
        if matches!(told, Told::Overtaken) {
            return left.into_iter().chain(self.overtake(l)).collect();
        }
        let turned = matches!(was, "working" | "blocked");
        let changed = l.chat.turn.state != was;
        let mut asks = lock(&self.areas.ask.asks);
        let Entry::Occupied(mut waiter) = asks.entry(key(&l.meta.id)) else {
            return left;
        };
        let Waiter::Summary(summary) = waiter.get_mut() else {
            return left;
        };
        let begun = summary.taken || summary.over.is_some() || turned;
        let over = matches!(told, Told::Over);
        let ended = match told {
            Told::Taken => {
                asked(l);
                (summary.taken, summary.said) = (true, None);
                false
            }
            Told::Said(text) if summary.taken => {
                summary.said = Some(text);
                false
            }
            Told::Settled | Told::Over if let Some(text) = summary.whole() => {
                summary.tx.send(text).ok();
                waiter.remove();
                return Vec::new();
            }
            Told::Said(_) | Told::Unsaid => true,
            Told::Over => begun,
            Told::Failed => begun || changed,
            Told::Settled | Told::Overtaken | Told::Nothing => false,
        };
        if !ended {
            return Vec::new();
        }
        waiter.remove();
        let rest = if over { l.turn_over() } else { Vec::new() };
        rest.into_iter().chain(l.chat.unsaid(now())).collect()
    }

    pub(in crate::hub) fn no_summary(&self, id: &str) {
        lock(&self.areas.ask.asks).remove(&key(id));
    }
}
