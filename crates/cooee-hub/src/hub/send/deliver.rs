//! Delivering a message into a live turn: composing its prompt, storing it as sent, and the queue.

use std::{fs, path::PathBuf, sync::Mutex, time::Instant};

use cooee_core::{Body, Calls as _, Change, Item, Queued, ShedError, Via, routines::Mark};

use crate::hub::{Hub, HubError, Upload, live::Live, lock, now, refused};

impl Hub {
    pub(in crate::hub) fn deliver(
        &self,
        live: &Mutex<Live>,
        q: Queued,
        before: &str,
    ) -> Result<Item, HubError> {
        let start = cooee_core::clock::instant();
        let (terminal, ended, handover, prompt, dir) = {
            let mut l = lock(live);
            l.sending.push(q.random_id.clone());
            let handover = l.meta.handover.clone();
            let before = if !before.trim().is_empty() {
                before
            } else if l.meta.asked_by.is_empty() {
                handover.as_str()
            } else {
                crate::hub::ask::OWNER_NOTE
            };
            let prompt = self.compose(&l, &q, before);
            let ended = l.chat.turn.state == "ended";
            (
                l.meta.terminal.clone(),
                ended,
                handover,
                prompt,
                self.files.join(&l.meta.id),
            )
        };
        let files = q.files.iter().map(|f| dir.join(f));
        let sent = self.prompt(&terminal, ended, (prompt.trim(), files));
        let mut l = lock(live);
        l.sending.retain(|r| *r != q.random_id);
        let mismatch = match &sent {
            Ok(()) => self.shed_seen(None),
            Err(HubError::Shed(e)) => self.shed_seen(Some(e)),
            Err(_) => false,
        };
        if let (true, Err(e)) = (mismatch, &sent) {
            let item = l.chat.push(
                now(),
                0,
                Body::Note {
                    text: e.to_string(),
                },
            );
            if let Err(e) = l.publish(self, vec![Change::Item(item)]) {
                cooee_core::note!("cooee: {e}");
            }
        }
        let stored = sent.and_then(|()| self.store_sent(&mut l, q, start, &handover));
        let held = if l.sending.is_empty() {
            std::mem::take(&mut l.held)
        } else {
            Vec::new()
        };
        let after: Vec<_> = held.into_iter().map(|e| self.applied(&mut l, e)).collect();
        drop(l);
        for a in after {
            self.after(live, a);
        }
        stored
    }

    pub(in crate::hub) fn store_sent(
        &self,
        live: &mut Live,
        q: Queued,
        start: Instant,
        handover: &str,
    ) -> Result<Item, HubError> {
        if !handover.is_empty() && live.meta.handover == handover {
            live.meta.handover.clear();
            self.save(live)?;
        }
        live.sent = Some(start);
        if let Some(card) = q
            .denied
            .or(q.acted)
            .and_then(|c| live.chat.items.iter().find(|i| i.id == c))
        {
            return Ok(card.clone());
        }
        let first = live.meta.random_id == q.random_id;
        let body = Body::You {
            text: q.text,
            random_id: q.random_id,
            files: q.files,
            routine: q.routine,
            via: q.via,
        };
        let item = live.chat.push(now(), 0, body);
        if first {
            live.pending = None;
        }
        live.publish(self, vec![Change::Item(item.clone())])?;
        Ok(item)
    }

    pub(in crate::hub) fn prompt(
        &self,
        terminal: &str,
        ended: bool,
        (prompt, files): (&str, impl Iterator<Item = PathBuf>),
    ) -> Result<(), HubError> {
        let got = ended.then(|| self.shed.get(terminal));
        match got {
            Some(Err(e)) if e.code() == Some(cooee_core::shed_proto::ErrorCode::NoSuchTerminal) => {
                return Err(e.into());
            }
            Some(t) if !t.as_ref().is_ok_and(crate::hub::terminal_alive) => {
                return Err(HubError::Refused(
                    "the agent stopped, so it can't take the message".to_owned(),
                ));
            }
            _ => {}
        }
        let mut attachments = Vec::new();
        for path in files {
            let data = fs::read(&path).map_err(|e| refused(&path, &e))?;
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let name = name.splitn(3, '-').last().unwrap_or_default();
            let handle = self
                .shed
                .attach(terminal, name, &data)
                .map_err(|e| match e {
                    ShedError::Rpc(r) => {
                        HubError::Refused(format!("shed refused {name}: {}", r.message))
                    }
                    e => e.into(),
                })?;
            attachments.push(handle);
        }
        Ok(self.shed.prompt_with(terminal, prompt, attachments)?)
    }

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

    pub(in crate::hub) fn enqueue(
        &self,
        id: &str,
        random_id: &str,
        make: impl FnOnce(&Live) -> Result<Queued, HubError>,
    ) -> Result<Vec<Queued>, HubError> {
        let live = self.live(id)?;
        let mut l = lock(&live);
        let have = l.meta.queue.iter().any(|q| q.random_id == random_id);
        if have || Self::sent(&l, random_id).is_some() {
            return Ok(l.meta.queue.clone());
        }
        let q = make(&l)?;
        l.meta.queue.push(q);
        self.queued(&mut l)?;
        let next = self.drain(&mut l)?;
        drop(l);
        self.send_next(&live, next)?;
        Ok(lock(&live).meta.queue.clone())
    }

    /// Takes queued message `random_id` out of the queue; with `now`, sends it into the turn in progress (steers).
    pub fn unqueue(&self, id: &str, random_id: &str, now: bool) -> Result<Vec<Queued>, HubError> {
        let live = self.live(id)?;
        let mut l = lock(&live);
        let Some(at) = l.meta.queue.iter().position(|q| q.random_id == random_id) else {
            return Err(HubError::Refused(
                "that message isn't queued any more".to_owned(),
            ));
        };
        let q = l.meta.queue.remove(at);
        if !now {
            self.unacted(&mut l, &q)?;
        }
        self.queued(&mut l)?;
        drop(l);
        self.send_next(&live, now.then_some(q))?;
        Ok(lock(&live).meta.queue.clone())
    }
}
