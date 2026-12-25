use std::time::Instant;

use cooee_core::{Body, Queued};

use crate::hub::{Hub, HubError, live::Live, lock, start::opening};

const PROOF_WAIT: u64 = 5_000;

const KEPT_FOR: u64 = 60 * 60_000;

pub(in crate::hub) struct Unsure {
    pub(super) q: Queued,
    pub(super) prompt: String,
    pub(super) handover: String,
    pub(super) start: Instant,
    pub(super) at: u64,
    pub(super) told: bool,
}

#[derive(Default)]
pub(in crate::hub) struct Proof {
    pub(super) unsure: Vec<Unsure>,
    pub(super) accepted: Vec<String>,
    pub(in crate::hub) untaken: bool,
}

impl Live {
    pub(in crate::hub) fn unproven(&self) -> bool {
        self.proof.unsure.iter().any(|u| !u.told)
    }

    pub(in crate::hub) fn unproven_id(&self, random_id: &str) -> bool {
        let mut open = self.proof.unsure.iter().filter(|u| !u.told);
        open.any(|u| u.q.random_id == random_id)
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
        let Some(at) = l.proof.unsure.iter().position(|u| u.prompt == prompt) else {
            return;
        };
        let u = l.proof.unsure.remove(at);
        if Self::sent(l, &u.q.random_id).is_some() {
            return;
        }
        if let Err(e) = self.store_sent(l, u.q, u.start, &u.handover) {
            cooee_core::note!("cooee: {e}");
        }
    }

    pub(in crate::hub) fn settle_unsure(&self, now: u64) {
        let mut waiting = self.all();
        waiting.retain(|live| lock(live).proof.due(now));
        if waiting.is_empty() || self.shed.hello().is_err() {
            return;
        }
        for live in waiting {
            let mut l = lock(&live);
            if !l.sending.is_empty() || !l.proof.due(now) {
                continue;
            }
            for (id, what) in l.proof.tell(now) {
                if !l.meta.queue.iter().any(|q| q.random_id == id) {
                    continue;
                }
                if let Err(e) = l.waits(self, &what, "may not have reached the bot") {
                    cooee_core::note!("cooee: {e}");
                }
            }
            let idle = l.proof.untaken && l.pending.is_none();
            let (member, given) = (l.meta.clone(), given(&l));
            drop(l);
            if idle {
                self.idle_again(&member.terminal);
            }
            if !member.room.is_empty()
                && let Err(e) = self.unheard(&member, given)
            {
                cooee_core::note!("cooee: {e}");
            }
        }
    }
}

impl Proof {
    fn due(&mut self, now: u64) -> bool {
        self.unsure.retain(|u| !u.told || now < u.at + KEPT_FOR);
        if self.unsure.is_empty() {
            self.accepted.clear();
        }
        self.unsure.iter().any(|u| u.due(now))
    }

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
    let mine = format!("{}-{}-", member.meta.room, member.meta.profile);
    let turns = member.chat.items.iter().filter_map(|i| match &i.body {
        Body::You { random_id, .. } => random_id.strip_prefix(&mine)?.parse().ok(),
        _ => None,
    });
    turns.max()
}

impl Live {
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
