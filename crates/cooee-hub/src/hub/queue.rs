use std::sync::Mutex;

use cooee_core::{Queued, Via, api::StreamEvent, routines::Mark};

use super::{Hub, HubError, Upload, live::Live, lock, now, start::opening};

const FIRST_WAIT: u64 = 30_000;

const MOST_WAITS: u32 = 5;

const OWNER: u64 = u64::MAX;

#[derive(Debug, Default)]
pub(super) struct Again {
    tries: u32,
    at: u64,
}

impl Again {
    pub(super) fn failed(&mut self, now: u64, why: &HubError) {
        self.wait(now);
        if asks_owner(why) {
            self.at = OWNER;
        }
    }

    fn wait(&mut self, now: u64) {
        let wait = FIRST_WAIT << self.tries.min(MOST_WAITS);
        self.tries += 1;
        self.at = now + wait;
    }

    pub(super) const fn due(&mut self) {
        if self.at != OWNER {
            self.at = 0;
        }
    }
}

const fn asks_owner(why: &HubError) -> bool {
    matches!(why, HubError::Unsure(_) | HubError::Refused(_))
}

impl Live {
    pub(super) fn has_waiting(&self) -> bool {
        let mut queue = self.meta.queue.iter();
        queue.any(|q| waits_until(self, q) != OWNER)
    }

    pub(super) fn settled(&self) -> bool {
        !self.reach.restarting && self.sending.is_empty() && !self.unproven()
    }

    pub(super) fn wait_longer(&mut self, now: u64) {
        let mut queue = self.meta.queue.iter();
        let next = queue.find(|q| waits_until(self, q) != OWNER);
        if let Some(id) = next.map(|q| q.random_id.clone()) {
            let again = self.again.entry(id).or_default();
            if again.at <= now {
                again.wait(now);
            }
        }
    }
}

impl Hub {
    /// Queues the owner's message, sent `via` voice or typed, for when the turn ends (between turns it goes at once); once per `random_id`.
    pub fn queue(
        &self,
        id: &str,
        text: &str,
        random_id: &str,
        files: &[Upload],
        via: Option<Via>,
    ) -> Result<Vec<Queued>, HubError> {
        let live = self.live(id)?;
        if self.mentioned(&live, text, random_id, files)?.is_some() {
            return Ok(lock(&live).meta.queue.clone());
        }
        self.queue_as(id, (text, random_id), files, (None, via))
    }

    /// [`Hub::queue`] by `routine` (#75) when given, not the owner, sent `via` voice or typed.
    pub fn queue_as(
        &self,
        id: &str,
        (text, random_id): (&str, &str),
        files: &[Upload],
        (routine, via): (Option<Mark>, Option<Via>),
    ) -> Result<Vec<Queued>, HubError> {
        self.enqueue(id, random_id, |l| {
            Ok(Queued {
                routine,
                via,
                ..self.take(l, text, random_id, files)?
            })
        })
    }

    pub(super) fn enqueue(
        &self,
        id: &str,
        random_id: &str,
        make: impl FnOnce(&Live) -> Result<Queued, HubError>,
    ) -> Result<Vec<Queued>, HubError> {
        let live = self.live(id)?;
        let mut l = lock(&live);
        let have = l.meta.queue.iter().any(|q| q.random_id == random_id);
        if !have {
            if Self::sent(&l, random_id).is_some() {
                return Ok(l.meta.queue.clone());
            }
            on_its_way(&l, random_id)?;
            l.not_first(random_id)?;
            let q = make(&l)?;
            if between(&l) && !l.has_waiting() {
                l.sending.push(q.random_id.clone());
                drop(l);
                self.send_next(&live, Some(q))?;
                return Ok(lock(&live).meta.queue.clone());
            }
            l.meta.queue.push(q);
            self.queued(&mut l)?;
        }
        let next = Self::drain(&mut l, now());
        drop(l);
        if let Err(e) = self.send_queued(&live, next) {
            cooee_core::note!("cooee: {id}: kept in the queue: {e}");
        }
        Ok(lock(&live).meta.queue.clone())
    }

    /// Takes queued message `random_id` out of the queue; with `now`, sends it into the turn in progress (steers).
    pub fn unqueue(&self, id: &str, random_id: &str, now: bool) -> Result<Vec<Queued>, HubError> {
        let live = self.live(id)?;
        let mut l = lock(&live);
        on_its_way(&l, random_id)?;
        let q = l.meta.queue.iter().find(|q| q.random_id == random_id);
        let q = q.cloned();
        let q = q.ok_or_else(|| refused("that message isn't queued any more"))?;
        if now {
            l.not_yours()?;
            if l.pending().is_some() {
                let why = "that message waits for the chat's first one to go".to_owned();
                return Err(HubError::Stale(why));
            }
            l.sending.push(q.random_id.clone());
            drop(l);
            self.send_queued(&live, Some(q))?;
        } else {
            self.unlist(&mut l, random_id)?;
            self.unacted(&mut l, &q)?;
            drop(l);
        }
        Ok(lock(&live).meta.queue.clone())
    }

    pub(super) fn drain(live: &mut Live, now: u64) -> Option<Queued> {
        let next = next_up(live, now).cloned()?;
        live.sending.push(next.random_id.clone());
        Some(next)
    }

    pub(super) fn send_next(
        &self,
        live: &Mutex<Live>,
        next: Option<Queued>,
    ) -> Result<(), HubError> {
        let Some(q) = next else { return Ok(()) };
        match self.deliver(live, q.clone(), "") {
            Err(e) if lock(live).gone_there(&e) => self.keep_for_restart(live, q),
            sent => sent.map(drop),
        }
    }

    pub(super) fn send_queued(
        &self,
        live: &Mutex<Live>,
        next: Option<Queued>,
    ) -> Result<(), HubError> {
        let what = next.as_ref().map_or_else(String::new, |q| opening(&q.text));
        self.said_refused(live, &what, self.send_next(live, next))
    }

    pub(super) fn said_refused(
        &self,
        live: &Mutex<Live>,
        what: &str,
        sent: Result<(), HubError>,
    ) -> Result<(), HubError> {
        let why = match &sent {
            Err(HubError::Refused(why)) => {
                format!("couldn’t be sent: {}", why.trim_end_matches('.'))
            }
            _ => return sent,
        };
        lock(live).waits(self, what, &why)?;
        sent
    }

    pub(super) fn send_waiting(&self, now: u64) {
        let ready = |l: &Live| {
            let idle = matches!(l.chat.turn.state.as_str(), "done" | "error") || l.lost();
            idle && next_up(l, now).is_some()
        };
        let mut waiting = self.all();
        waiting.retain(|live| ready(&lock(live)));
        if waiting.is_empty() || self.shed.hello().is_err() {
            return;
        }
        for live in waiting {
            let next = {
                let mut l = lock(&live);
                self.load(&mut l).map(|()| {
                    Some(())
                        .filter(|()| ready(&l))
                        .and_then(|()| Self::drain(&mut l, now))
                })
            };
            let sent = next.map_err(HubError::from);
            if let Err(e) = sent.and_then(|q| self.send_queued(&live, q)) {
                cooee_core::note!("cooee: kept in the queue: {e}");
            }
        }
    }

    pub(super) fn unlist(&self, live: &mut Live, random_id: &str) -> Result<(), HubError> {
        let before = live.meta.queue.len();
        live.meta.queue.retain(|q| q.random_id != random_id);
        if live.meta.queue.len() == before {
            return Ok(());
        }
        live.again.remove(random_id);
        self.queued(live)
    }

    pub(super) fn wait_unsure(
        &self,
        live: &mut Live,
        q: &Queued,
        why: &HubError,
    ) -> Result<(), HubError> {
        if live
            .meta
            .queue
            .iter()
            .any(|have| have.random_id == q.random_id)
        {
            return Ok(());
        }
        live.meta.queue.push(q.clone());
        let again = live.again.entry(q.random_id.clone()).or_default();
        again.failed(now(), why);
        self.queued(live)
    }

    pub(super) fn queued(&self, live: &mut Live) -> Result<(), HubError> {
        self.save(live)?;
        let queue = live.meta.queue.clone();
        live.emit(StreamEvent::Queue(queue));
        Ok(())
    }
}

fn waits_until(live: &Live, q: &Queued) -> u64 {
    live.again.get(&q.random_id).map_or(0, |a| a.at)
}

fn between(live: &Live) -> bool {
    let busy = ["working", "blocked", "ended", "connecting", "unconnected"];
    (!busy.contains(&live.chat.turn.state.as_str()) || live.lost()) && free(live)
}

pub(super) fn free(live: &Live) -> bool {
    live.pending().is_none()
        && !live.reach.refresh.open()
        && !live.meta.closed
        && !live.screen_kept()
        && live.settled()
}

fn next_up(live: &Live, now: u64) -> Option<&Queued> {
    let mut queue = live.meta.queue.iter();
    let next = queue.find(|q| waits_until(live, q) != OWNER)?;
    (between(live) && now >= waits_until(live, next)).then_some(next)
}

pub(super) fn on_its_way(live: &Live, random_id: &str) -> Result<(), HubError> {
    if live.sending.iter().any(|r| r == random_id) || live.unproven_id(random_id) {
        let why = "that message is still on its way".to_owned();
        return Err(HubError::Stale(why));
    }
    Ok(())
}

fn refused(why: &str) -> HubError {
    HubError::Refused(why.to_owned())
}

#[cfg(test)]
mod tests;
