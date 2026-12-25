use std::sync::Mutex;

use cooee_core::{Queued, Via, api::StreamEvent, routines::Mark};

use super::{Hub, HubError, Upload, live::Live, lock};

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
            let q = make(&l)?;
            l.meta.queue.push(q);
            self.queued(&mut l)?;
        }
        let next = Self::drain(&mut l);
        drop(l);
        let new = next.as_ref().is_some_and(|q| q.random_id == random_id) && !have;
        if let Err(e) = self.send_next(&live, next) {
            if new {
                self.unlist(&mut lock(&live), random_id)?;
                return Err(e);
            }
            cooee_core::note!("cooee: {id}: kept in the queue: {e}");
        }
        Ok(lock(&live).meta.queue.clone())
    }

    /// Takes queued message `random_id` out of the queue; with `now`, sends it into the turn in progress (steers).
    pub fn unqueue(&self, id: &str, random_id: &str, now: bool) -> Result<Vec<Queued>, HubError> {
        let live = self.live(id)?;
        let mut l = lock(&live);
        if l.sending.iter().any(|r| r == random_id) {
            return Err(refused("that message is already on its way"));
        }
        let q = l.meta.queue.iter().find(|q| q.random_id == random_id);
        let q = q.cloned();
        let q = q.ok_or_else(|| refused("that message isn't queued any more"))?;
        if now {
            l.sending.push(q.random_id.clone());
            drop(l);
            self.send_next(&live, Some(q))?;
        } else {
            self.unlist(&mut l, random_id)?;
            self.unacted(&mut l, &q)?;
            drop(l);
        }
        Ok(lock(&live).meta.queue.clone())
    }

    pub(super) fn drain(live: &mut Live) -> Option<Queued> {
        let between = !matches!(
            live.chat.turn.state.as_str(),
            "working" | "blocked" | "ended"
        );
        if !between || live.meta.closed || !live.sending.is_empty() {
            return None;
        }
        let next = live.meta.queue.first().cloned()?;
        live.sending.push(next.random_id.clone());
        Some(next)
    }

    pub(super) fn send_next(
        &self,
        live: &Mutex<Live>,
        next: Option<Queued>,
    ) -> Result<(), HubError> {
        next.map_or(Ok(()), |q| self.deliver(live, q, "").map(drop))
    }

    pub(super) fn send_waiting(&self) {
        let ready = |l: &Live| !l.meta.queue.is_empty() && l.chat.turn.state == "done";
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
                        .and_then(|()| Self::drain(&mut l))
                })
            };
            let sent = next.map_err(HubError::from);
            if let Err(e) = sent.and_then(|q| self.send_next(&live, q)) {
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
        self.queued(live)
    }

    fn queued(&self, live: &mut Live) -> Result<(), HubError> {
        self.save(live)?;
        let queue = live.meta.queue.clone();
        live.emit(StreamEvent::Queue(queue));
        Ok(())
    }
}

fn refused(why: &str) -> HubError {
    HubError::Refused(why.to_owned())
}

#[cfg(test)]
mod tests;
