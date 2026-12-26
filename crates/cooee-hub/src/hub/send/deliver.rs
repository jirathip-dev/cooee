use std::{fs, path::PathBuf, sync::Mutex};

use cooee_core::{
    Body, Calls as _, Change, Item, Queued, ShedError,
    shed_proto::{ErrorCode, Reported},
};

use super::unsure::Unsure;
use crate::hub::{
    Hub, HubError,
    live::{After, Live},
    lock, now, refused,
};

impl Hub {
    pub(in crate::hub) fn deliver(
        &self,
        live: &Mutex<Live>,
        q: Queued,
        before: &str,
    ) -> Result<Item, HubError> {
        let start = cooee_core::clock::instant();
        let (terminal, was, (handover, skills), prompt, dir) = {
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
            let (skills, news) = self.skill_news(&l, &q).unzip();
            let before = [before.trim_end(), news.as_deref().unwrap_or_default()];
            let before = before.join("\n\n");
            let prompt = self.compose(&l, &q, before.trim()).trim().to_owned();
            let from_idle = l.was_idle();
            l.proof.unsure.retain(|u| u.q.random_id != q.random_id);
            (
                l.meta.terminal.clone(),
                (l.chat.turn.state.clone(), from_idle),
                (handover, skills),
                prompt,
                self.files.join(&l.meta.id),
            )
        };
        let files = q.files.iter().map(|f| dir.join(f));
        let sent = self.prompt(&terminal, (&was.0, was.1), (&prompt, files));
        let mut l = lock(live);
        self.judged(&mut l, &q.random_id, &sent);
        let id = q.random_id.clone();
        let sending = Unsure {
            q,
            prompt,
            handover,
            skills,
            start,
            at: now(),
            told: false,
            aside: !was.1,
        };
        let stored = self.kept(&mut l, sent, sending);
        let after = self.let_go(&mut l);
        let proven = Self::sent(&l, &id);
        drop(l);
        for a in after {
            self.after(live, a);
        }
        match proven {
            Some(item) if matches!(stored, Err(HubError::Unsure(_))) => Ok(item),
            _ => stored,
        }
    }

    fn kept(&self, l: &mut Live, sent: Result<(), HubError>, u: Unsure) -> Result<Item, HubError> {
        let Err(e) = sent else {
            l.proof.untaken = false;
            if !l.proof.unsure.is_empty() || !l.sending.is_empty() {
                l.proof.accepted.push(u.prompt.clone());
            }
            return self.store_sent(l, u);
        };
        if !matches!(e, HubError::Unsure(_)) {
            return Err(e);
        }
        let card = card_of(l, &u.q);
        if card.is_some() {
            self.wait_unsure(l, &u.q, &e)?;
        }
        l.proof.unsure.push(u);
        card.ok_or(e)
    }

    fn let_go(&self, l: &mut Live) -> Vec<Option<After>> {
        let held = if l.sending.is_empty() {
            std::mem::take(&mut l.held)
        } else {
            Vec::new()
        };
        held.into_iter().map(|e| self.applied(l, e)).collect()
    }

    fn judged(&self, l: &mut Live, random_id: &str, sent: &Result<(), HubError>) {
        l.sending.retain(|r| r != random_id);
        let mismatch = match sent {
            Ok(()) => self.shed_seen(None),
            Err(HubError::Shed(e) | HubError::Unsure(e)) => self.shed_seen(Some(e)),
            Err(_) => false,
        };
        if let (true, Err(e)) = (mismatch, sent)
            && let Err(e) = l.note(self, e.to_string())
        {
            cooee_core::note!("cooee: {e}");
        }
        let queued = l.meta.queue.iter().any(|q| q.random_id == random_id);
        if let (true, Err(e)) = (queued, sent) {
            let again = l.again.entry(random_id.to_owned()).or_default();
            again.failed(now(), e);
        }
    }

    pub(in crate::hub) fn store_sent(
        &self,
        live: &mut Live,
        sent: Unsure,
    ) -> Result<Item, HubError> {
        let q = sent.q;
        let handed = !sent.handover.is_empty() && live.meta.handover == sent.handover;
        if handed {
            live.meta.handover.clear();
        }
        let told = sent.skills.is_some();
        if let Some(mark) = sent.skills {
            live.meta.skills = mark;
        }
        if handed || told {
            self.save(live)?;
        }
        live.sent = Some(sent.start);
        self.unlist(live, &q.random_id)?;
        if let Some(card) = card_of(live, &q) {
            return Ok(card);
        }
        let first = live.meta.random_id == q.random_id;
        let body = Body::You {
            text: q.text,
            random_id: q.random_id,
            files: q.files,
            routine: q.routine,
            via: q.via,
            aside: sent.aside,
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
        (was, from_idle): (&str, bool),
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
        let given = working.and_then(|()| given().map_err(unsure));
        if from_idle && matches!(given, Err(HubError::Shed(_))) {
            self.idle_again(terminal);
        }
        given
    }

    pub(in crate::hub) fn idle_again(&self, terminal: &str) {
        let idle = Reported {
            state: "done".to_owned(),
            ..Reported::default()
        };
        self.shed.state(terminal, &idle).ok();
    }
}

fn card_of(live: &Live, q: &Queued) -> Option<Item> {
    let card = q.denied.or(q.acted)?;
    live.chat.items.iter().find(|i| i.id == card).cloned()
}

fn unsure(e: ShedError) -> HubError {
    match e.code() {
        Some(ErrorCode::Internal) | None => HubError::Unsure(e),
        Some(_) => HubError::Shed(e),
    }
}
