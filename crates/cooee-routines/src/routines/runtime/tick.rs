use std::sync::{Arc, PoisonError};

use super::{Host, Launch, Runner, alert};
use crate::{
    Body,
    routines::{FAILS, Fields, Outcome, Paused, Place, Routine, Run, UNREAD},
};

impl<H: Host> Runner<H> {
    /// Runs each routine whose due time passed by `now` and came before its end, once, and records it, then ends each whose end time passed; a paused or ended one only moves on (no burst when it resumes).
    pub fn tick(self: &Arc<Self>, now: u64) {
        let offset = self.offset(now);
        self.consolidate(now, offset);
        self.heartbeat(now, offset);
        let _held = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut book = match self.file.load() {
            Ok(book) => book,
            Err(e) => return crate::note!("cooee: routines: {e}"),
        };
        let settled = self.settle(&mut book.routines);
        let made = book.routines.iter().any(|r| r.made_at == 0);
        for r in book.routines.iter_mut().filter(|r| r.made_at == 0) {
            r.made_at = now;
        }
        let quiet: Vec<(Routine, u64)> = book
            .routines
            .iter_mut()
            .filter_map(|r| r.silence(now).map(|m| (r.clone(), m)))
            .collect();
        if (made || settled || !quiet.is_empty())
            && let Err(e) = self.file.save(&book)
        {
            crate::note!("cooee: routines: {e}");
        }
        for (r, m) in quiet {
            let body = format!("no signed POST for {m} min");
            let title = format!("Routine {} is silent", r.name);
            self.hub
                .alert(&alert(title, body.clone(), &r.id, "/routines".to_owned()));
            self.note(&r, &body);
        }
        for at in 0..book.routines.len() {
            let Some(r) = book.routines.get_mut(at) else {
                continue;
            };
            let last = r.ends_at.map_or(now, |end| end.saturating_sub(1));
            let due = r.due(now.min(last), offset);
            if let Some(due) = due {
                if r.paused.is_none() && self.admit_due(r, now).is_ok() && !self.unread(r) {
                    let outcome = self.run(r, &r.text(&Fields::Due(due, offset)), &r.key(due));
                    self.count(r, &outcome, now);
                    self.record(r, r.key(due), outcome, now);
                }
                r.last_due = due;
            }
            let ended = r.end(now);
            if (ended || due.is_some())
                && let Err(e) = self.file.save(&book)
            {
                crate::note!("cooee: routines: {e}");
            }
        }
    }

    pub(super) fn record(&self, r: &mut Routine, key: String, outcome: Outcome, now: u64) {
        if let (Outcome::Failed { .. }, Place::Chat { thread }) = (&outcome, &r.place)
            && !self.hub.thread(thread).is_ok_and(|t| !t.closed)
        {
            r.paused = Some(Paused::ChatGone {
                thread: thread.clone(),
            });
            let title = format!("Routine {} paused", r.name);
            let body = "its chat was closed or deleted".to_owned();
            self.hub
                .alert(&alert(title, body, &r.id, "/routines".to_owned()));
        }
        let failed = match &outcome {
            Outcome::Ran { .. } => Some(false),
            Outcome::Failed { .. } => Some(true),
            Outcome::Skipped { .. } => None,
        };
        if let Some(by) = failed.and_then(|f| r.streak.ran(f))
            && r.paused.is_none()
        {
            r.paused = Some(Paused::Stalled { by });
            let why = match &outcome {
                Outcome::Failed { why } => why.as_str(),
                _ => "",
            };
            let text = format!(
                "Paused routine {}: its last {FAILS} runs failed ({why}). Resume it in Settings › routines.",
                r.name
            );
            if let Err(e) = self.hub.say(chat(r), Body::Note { text }) {
                crate::note!("cooee: routines: {}: {e}", r.id);
            }
        }
        let run = Run {
            at: now,
            key,
            outcome,
        };
        r.ran(&run);
        r.last_run = Some(run);
    }

    pub(super) fn unread(self: &Arc<Self>, r: &mut Routine) -> bool {
        let Some(Run {
            outcome: Outcome::Ran { thread, .. },
            ..
        }) = &r.last_run
        else {
            return false;
        };
        let Some(by) = r.streak.read(self.hub.unseen(thread)) else {
            return false;
        };
        r.paused = Some(Paused::Stalled { by });
        let runner = Arc::downgrade(self);
        let id = r.id.clone();
        let then = Box::new(move |option: &str| {
            let runner = runner.upgrade().ok_or("cooee is stopping")?;
            runner.keep(&id, option == "keep", super::now())
        });
        let what = format!(
            "Routine {}: its last {UNREAD} results went unread. Keep running?",
            r.name
        );
        if let Err(e) = self.hub.ask_keep(chat(r), what, then) {
            crate::note!("cooee: routines: {}: {e}", r.id);
        }
        true
    }

    pub(super) fn run(&self, r: &Routine, text: &str, key: &str) -> Outcome {
        match &r.script {
            Some(s) => self.script(r, s, key),
            None => self.prompt(r, text, key),
        }
    }

    pub(super) fn prompt(&self, r: &Routine, text: &str, key: &str) -> Outcome {
        let mark = r.mark();
        let ran = match &r.place {
            Place::Chat { thread } => self
                .hub
                .queue_as(thread, (text, key), &mark)
                .map(|()| thread.clone()),
            Place::NewThread { who } => {
                let launch = Launch {
                    text,
                    key,
                    routine: &mark,
                    policy: None,
                };
                self.hub.start(who, launch)
            }
        };
        ran.map_or_else(
            |why| Outcome::Failed { why },
            |thread| Outcome::Ran {
                thread,
                broke: None,
            },
        )
    }
}

pub(super) fn chat(r: &Routine) -> &str {
    match &r.place {
        Place::Chat { thread } => thread,
        Place::NewThread { .. } => &r.made_in,
    }
}
