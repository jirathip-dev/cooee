use std::time::Instant;

use cooee_core::Queued;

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
        let Some(at) = l
            .proof
            .unsure
            .iter()
            .position(|u| u.prompt == prompt.trim())
        else {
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
        let due = |l: &Live| {
            l.proof
                .unsure
                .iter()
                .any(|u| !u.told && now >= u.at + PROOF_WAIT)
        };
        let mut waiting = self.all();
        waiting.retain(|live| {
            let mut l = lock(live);
            l.proof.unsure.retain(|u| !u.told || now < u.at + KEPT_FOR);
            due(&l)
        });
        if waiting.is_empty() || self.shed.hello().is_err() {
            return;
        }
        for live in waiting {
            let mut l = lock(&live);
            let mut texts = Vec::new();
            for u in l
                .proof
                .unsure
                .iter_mut()
                .filter(|u| now >= u.at + PROOF_WAIT)
            {
                if !std::mem::replace(&mut u.told, true) {
                    texts.push((u.q.random_id.clone(), opening(&u.q.text)));
                }
            }
            texts.retain(|(id, _)| l.meta.queue.iter().any(|q| q.random_id == *id));
            for (_, what) in texts {
                let done = l.waits(self, &what, "may not have reached the bot");
                if let Err(e) = done {
                    cooee_core::note!("cooee: {e}");
                }
            }
            let idle = l.proof.untaken && l.sending.is_empty();
            let terminal = l.meta.terminal.clone();
            drop(l);
            if idle {
                self.idle_again(&terminal);
            }
        }
    }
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
