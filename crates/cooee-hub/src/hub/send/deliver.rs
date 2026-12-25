use std::{fs, path::PathBuf, sync::Mutex, time::Instant};

use cooee_core::{
    Body, Calls as _, Change, Item, Queued, ShedError,
    shed_proto::{ErrorCode, EventKind, Reported},
};

use crate::hub::{Hub, HubError, live::Live, lock, now, refused};

impl Hub {
    pub(in crate::hub) fn deliver(
        &self,
        live: &Mutex<Live>,
        q: Queued,
        before: &str,
    ) -> Result<Item, HubError> {
        let start = cooee_core::clock::instant();
        let (terminal, was, handover, prompt, dir) = {
            let mut l = lock(live);
            if !l.sending.contains(&q.random_id) {
                l.sending.push(q.random_id.clone());
            }
            let handover = l.meta.handover.clone();
            let before = if !before.trim().is_empty() {
                before
            } else if l.meta.asked_by.is_empty() {
                handover.as_str()
            } else {
                crate::hub::ask::OWNER_NOTE
            };
            let prompt = self.compose(&l, &q, before);
            (
                l.meta.terminal.clone(),
                l.chat.turn.state.clone(),
                handover,
                prompt,
                self.files.join(&l.meta.id),
            )
        };
        let files = q.files.iter().map(|f| dir.join(f));
        let sent = self.prompt(&terminal, &was, (prompt.trim(), files));
        let idle = !matches!(was.as_str(), "working" | "blocked");
        let mut l = lock(live);
        let sent = self.judged(&mut l, &q.random_id, sent, idle);
        let settle = idle && sent.is_err();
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
        if settle {
            self.idle_again(&terminal);
        }
        stored
    }

    fn judged(
        &self,
        l: &mut Live,
        random_id: &str,
        sent: Result<(), HubError>,
        idle: bool,
    ) -> Result<(), HubError> {
        l.sending.retain(|r| r != random_id);
        let answered = idle && l.held.iter().any(|e| from_agent(&e.kind));
        let sent = match sent {
            Err(HubError::Unsure(_)) if answered => Ok(()),
            sent => sent,
        };
        let mismatch = match &sent {
            Ok(()) => self.shed_seen(None),
            Err(HubError::Shed(e) | HubError::Unsure(e)) => self.shed_seen(Some(e)),
            Err(_) => false,
        };
        if let (true, Err(e)) = (mismatch, &sent)
            && let Err(e) = l.note(self, e.to_string())
        {
            cooee_core::note!("cooee: {e}");
        }
        let queued = l.meta.queue.iter().any(|q| q.random_id == random_id);
        if let (true, Err(e)) = (queued, &sent) {
            let again = l.again.entry(random_id.to_owned()).or_default();
            again.failed(now(), e);
        }
        sent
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
        self.unlist(live, &q.random_id)?;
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
        was: &str,
        (prompt, files): (&str, impl Iterator<Item = PathBuf>),
    ) -> Result<(), HubError> {
        let got = (was == "ended").then(|| self.shed.get(terminal));
        match got {
            Some(Err(e)) if e.code() == Some(ErrorCode::NoSuchTerminal) => {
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
        let working = self.shed.working(terminal).map_err(HubError::from);
        let given = || self.shed.give(terminal, prompt, attachments);
        working.and_then(|()| given().map_err(unsure))
    }

    fn idle_again(&self, terminal: &str) {
        let idle = Reported {
            state: "done".to_owned(),
            ..Reported::default()
        };
        self.shed.state(terminal, &idle).ok();
    }
}

fn from_agent(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Text { .. }
            | EventKind::ToolCall { .. }
            | EventKind::Plan { .. }
            | EventKind::ApprovalRequest { .. }
            | EventKind::Reply { .. }
    )
}

fn unsure(e: ShedError) -> HubError {
    match e.code() {
        Some(ErrorCode::Internal) | None => HubError::Unsure(e),
        Some(_) => HubError::Shed(e),
    }
}
