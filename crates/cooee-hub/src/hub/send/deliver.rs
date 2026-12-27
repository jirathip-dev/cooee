use std::{fs, path::PathBuf, sync::Mutex};

use cooee_core::{
    Body, Calls as _, Change, Item, Queued, ShedError,
    shed_proto::{ErrorCode, Reported, RpcError},
};

use super::unsure::Unsure;
use crate::hub::{
    Hub, HubError,
    away::machine,
    live::{After, Live},
    lock, now, refused, terminal_alive,
};

impl Hub {
    pub(in crate::hub) fn deliver(
        &self,
        live: &Mutex<Live>,
        q: Queued,
        before: &str,
    ) -> Result<Item, HubError> {
        let start = cooee_core::clock::instant();
        self.hand_over(live, &q.random_id)?;
        let (terminal, was, (handover, skills), (prompt, tried), dir) = {
            let mut l = lock(live);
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
            let tried = self.trying(&mut l, &q.random_id, &prompt);
            l.turn_given(self, &q.random_id, &prompt);
            (
                l.meta.terminal.clone(),
                (l.chat.turn.state.clone(), from_idle),
                (handover, skills),
                (prompt, tried),
                self.files.join(&l.meta.id),
            )
        };
        let files = q.files.iter().map(|f| dir.join(f));
        let still = || self.still_wanted(live, &q.random_id, (&terminal, was.1));
        let give = |()| self.prompt(&terminal, (&was.0, was.1), (&prompt, files), still);
        let sent = tried.and_then(give);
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
        let stored = self.kept(&mut l, &terminal, sent, sending);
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

    fn kept(
        &self,
        l: &mut Live,
        terminal: &str,
        sent: Result<(), HubError>,
        u: Unsure,
    ) -> Result<Item, HubError> {
        let Err(e) = sent else {
            l.turn_sure(self, &u.q.random_id);
            l.proof.untaken = false;
            if !u.aside {
                l.proof.given = Some(terminal.to_owned());
            }
            if !l.proof.unsure.is_empty() || !l.sending.is_empty() {
                l.proof.accepted.push(u.prompt.clone());
            }
            return self.store_sent(l, u);
        };
        if !matches!(e, HubError::Unsure(_)) {
            self.untried(l, &u.q.random_id, &u.prompt);
            l.turn_refused(self, &u.q.random_id);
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
        let card = card_of(live, &q);
        let starts = card.is_some() && !sent.aside;
        if starts {
            live.meta.turn_from = live.chat.items.last().map_or(0, |i| i.id);
        }
        let saved = if handed || told || starts {
            self.save(live).map_err(HubError::from)
        } else {
            Ok(())
        };
        live.sent = Some(sent.start);
        let saved = saved.and(self.unlist(live, &q.random_id));
        if let Some(card) = card {
            live.publish(self, vec![])?;
            return saved.map(|()| card);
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
        live.publish(self, vec![Change::Item(item.clone())])?;
        if first && live.meta.first.take().is_some() {
            self.save(live)
                .unwrap_or_else(|e| cooee_core::note!("cooee: {e}"));
            live.reach.left = false;
            let turn = &mut live.chat.turn;
            if matches!(turn.state.as_str(), "connecting" | "unconnected") {
                "working".clone_into(&mut turn.state);
                turn.note = None;
                let turn = Change::State(turn.clone());
                live.publish(self, vec![turn])?;
            }
        }
        saved.map(|()| item)
    }

    pub(in crate::hub) fn prompt(
        &self,
        terminal: &str,
        (was, from_idle): (&str, bool),
        (prompt, files): (&str, impl Iterator<Item = PathBuf>),
        still: impl FnOnce() -> Result<(), HubError>,
    ) -> Result<(), HubError> {
        self.discard_first(terminal);
        if was == "ended" {
            self.takes(terminal)?;
        }
        let mut attachments = Vec::new();
        for path in files {
            let data = fs::read(&path).map_err(|e| refused(&path, &e))?;
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let name = name.splitn(3, '-').last().unwrap_or_default();
            let handle = self
                .shed
                .attach(terminal, name, &data)
                .map_err(|e| not_attached(name, e))?;
            attachments.push(handle);
        }
        let working = self.shed.working(terminal).map_err(HubError::from);
        let given = || self.shed.give(terminal, prompt, attachments);
        let ready = working.and_then(|()| still());
        let given = ready.and_then(|()| given().map_err(|e| unsure(terminal, e)));
        if from_idle && matches!(given, Err(HubError::Shed(_))) {
            self.idle_again(terminal);
        }
        given
    }

    fn takes(&self, terminal: &str) -> Result<(), HubError> {
        let t = self.shed.get(terminal)?;
        if terminal_alive(&t) {
            return Ok(());
        }
        if t.exit.is_none() || machine(terminal).is_some() {
            let gone = RpcError::new(ErrorCode::NoSuchTerminal, terminal);
            return Err(ShedError::Rpc(gone).into());
        }
        let why = "the agent stopped, so it can't take the message";
        Err(HubError::Refused(why.to_owned()))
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

fn not_attached(name: &str, e: ShedError) -> HubError {
    let unheard = matches!(
        e.code(),
        Some(ErrorCode::NoLink | ErrorCode::NoSuchTerminal)
    );
    match e {
        ShedError::Rpc(r) if !unheard => {
            HubError::Refused(format!("shed refused {name}: {}", r.message))
        }
        e => e.into(),
    }
}

fn unsure(terminal: &str, e: ShedError) -> HubError {
    match e.code() {
        Some(ErrorCode::NoLink) if machine(terminal).is_some() => HubError::Unsure(e),
        Some(ErrorCode::Internal) | None => HubError::Unsure(e),
        Some(_) => HubError::Shed(e),
    }
}
