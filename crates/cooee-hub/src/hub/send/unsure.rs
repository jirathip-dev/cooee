use std::time::Instant;

use cooee_core::{Body, Queued};

use crate::hub::{Hub, HubError, live::Live, lock, now, start::opening};

pub(in crate::hub) const PROOF_WAIT: u64 = 5_000;

const KEPT_FOR: u64 = 60 * 60_000;

pub(in crate::hub) struct Unsure {
    pub(super) q: Queued,
    pub(super) prompt: String,
    pub(super) handover: String,
    pub(super) skills: Option<String>,
    pub(super) start: Instant,
    pub(super) at: u64,
    pub(super) told: bool,
    pub(super) aside: bool,
}

#[derive(Default)]
pub(in crate::hub) struct Proof {
    pub(super) unsure: Vec<Unsure>,
    pub(super) accepted: Vec<String>,
    pub(in crate::hub) untaken: bool,
    pub(in crate::hub) given: Option<String>,
}

impl Live {
    pub(in crate::hub) fn unproven(&self) -> bool {
        self.proof.unsure.iter().any(|u| !u.told)
    }

    pub(in crate::hub) fn unproven_id(&self, random_id: &str) -> bool {
        let mut open = self.proof.unsure.iter().filter(|u| !u.told);
        open.any(|u| u.q.random_id == random_id)
    }

    pub(in crate::hub) fn unanswered(&self) -> bool {
        self.proof.given.as_ref() == Some(&self.meta.terminal)
    }

    pub(in crate::hub) fn was_idle(&mut self) -> bool {
        self.proof.untaken |= !matches!(self.chat.turn.state.as_str(), "working" | "blocked");
        self.proof.untaken
    }
}

impl Hub {
    pub(in crate::hub) fn taken(&self, l: &mut Live, prompt: &str) {
        l.proof.untaken = false;
        let prompt = prompt.trim();
        if let Some(at) = l.proof.accepted.iter().position(|p| p == prompt) {
            l.proof.accepted.remove(at);
            return;
        }
        if l.ambiguous(prompt) {
            return;
        }
        let Some(at) = l.proof.unsure.iter().position(|u| u.prompt == prompt) else {
            return self.first_taken(l, prompt);
        };
        let u = l.proof.unsure.remove(at);
        if Self::sent(l, &u.q.random_id).is_some() {
            return;
        }
        if let Err(e) = self.store_sent(l, u) {
            cooee_core::note!("cooee: {e}");
        }
    }

    pub(in crate::hub) fn settle_unsure(&self, now: u64) {
        let mut waiting = self.all();
        waiting.retain(|live| lock(live).due(now));
        if waiting.is_empty() || self.shed.hello().is_err() {
            return;
        }
        for live in waiting {
            let mut l = lock(&live);
            if !l.due(now) || !l.sending.is_empty() {
                continue;
            }
            let told = l.proof.tell(now);
            let tried = told.iter().filter_map(|(id, _)| turn_of(&l, id)).max();
            for (id, what) in told {
                if !l.meta.queue.iter().any(|q| q.random_id == id) {
                    continue;
                }
                if let Err(e) = l.waits(self, &what, "may not have reached the bot") {
                    cooee_core::note!("cooee: {e}");
                }
            }
            let idle = l.proof.untaken && l.pending().is_none();
            let (member, given) = (l.meta.clone(), given(&l));
            let overtaken = tried.is_some_and(|t| given > Some(t));
            if let Err(e) = l.unopened(self) {
                cooee_core::note!("cooee: {e}");
            }
            drop(l);
            if idle {
                self.idle_again(&member.terminal);
            }
            if !member.room.is_empty()
                && !overtaken
                && let Err(e) = self.unheard(&member, given)
            {
                cooee_core::note!("cooee: {e}");
            }
        }
    }
}

impl Hub {
    fn first_taken(&self, l: &mut Live, prompt: &str) {
        let Some(q) = l.pending().filter(|_| l.tried(prompt)).cloned() else {
            return;
        };
        let sent = Unsure {
            q,
            prompt: prompt.to_owned(),
            handover: String::new(),
            skills: None,
            start: cooee_core::clock::instant(),
            at: now(),
            told: false,
            aside: false,
        };
        if let Err(e) = self.store_sent(l, sent) {
            cooee_core::note!("cooee: {e}");
        }
    }
}

impl Proof {
    fn tell(&mut self, now: u64) -> Vec<(String, String)> {
        let due = self.unsure.iter_mut().filter(|u| u.due(now));
        due.map(|u| {
            u.told = true;
            (u.q.random_id.clone(), opening(&u.q.text))
        })
        .collect()
    }
}

impl Unsure {
    fn due(&self, now: u64) -> bool {
        !self.told && now >= self.at + PROOF_WAIT
    }
}

fn given(member: &Live) -> Option<u64> {
    let turns = member.chat.items.iter().filter_map(|i| match &i.body {
        Body::You { random_id, .. } => turn_of(member, random_id),
        _ => None,
    });
    turns.max()
}

fn turn_of(member: &Live, random_id: &str) -> Option<u64> {
    let mine = format!("{}-{}-", member.meta.room, member.meta.profile);
    random_id.strip_prefix(&mine)?.parse().ok()
}

impl Live {
    fn due(&mut self, now: u64) -> bool {
        let proof = &mut self.proof;
        proof.unsure.retain(|u| !u.told || now < u.at + KEPT_FOR);
        if proof.unsure.is_empty() && self.sending.is_empty() {
            proof.accepted.clear();
        }
        proof.unsure.iter().any(|u| u.due(now))
    }

    fn unopened(&mut self, hub: &Hub) -> Result<(), HubError> {
        let turn = &self.chat.turn;
        let shown = matches!(turn.state.as_str(), "connecting" | "unconnected");
        if shown || self.pending().is_none() {
            return Ok(());
        }
        self.doubted(hub)
    }

    pub(in crate::hub) fn doubted(&mut self, hub: &Hub) -> Result<(), HubError> {
        let why = self.meta.first.as_ref().and_then(|f| f.failed.clone());
        let why = why.unwrap_or_else(|| "The first message may not have reached it.".to_owned());
        self.unconnected(hub, why, true)
    }

    pub(in crate::hub) fn waits(
        &mut self,
        hub: &Hub,
        what: &str,
        why: &str,
    ) -> Result<(), HubError> {
        let text = format!("“{what}” {why}. It waits in the queue: send it again or remove it.");
        Ok(self.note(hub, text)?)
    }
}
