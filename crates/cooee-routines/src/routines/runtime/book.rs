use std::sync::{Arc, PoisonError};

use super::{Host, Runner, now};
use crate::{
    Body, Thread,
    routines::{Ask, Book, Edit, Mode, Place, Routine, Trigger},
};

impl<H: Host> Runner<H> {
    /// Every routine.
    pub fn list(&self) -> Result<Vec<Routine>, String> {
        self.file
            .load()
            .map(|b| b.routines)
            .map_err(|e| e.to_string())
    }

    /// Routine `r`'s public URL, when it is a webhook one and `[hooks]` is set.
    #[must_use]
    pub fn url(&self, r: &Routine) -> Option<String> {
        let hooks = self
            .hooks
            .as_ref()
            .filter(|_| matches!(r.trigger, Trigger::Webhook(_)))?;
        Some(hooks.inbound(&r.id))
    }

    pub(super) fn change<T>(
        &self,
        f: impl FnOnce(&mut Book) -> Result<T, String>,
    ) -> Result<T, String> {
        let _held = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut book = self.file.load().map_err(|e| e.to_string())?;
        let done = f(&mut book)?;
        self.file.save(&book).map_err(|e| e.to_string())?;
        Ok(done)
    }

    /// `create_routine` by thread `id`'s agent (`token`: its MCP token): a schedule is stored, then its chat gets the `Created routine` line.
    pub fn create(
        self: &Arc<Self>,
        (id, token): (&str, &str),
        ask: Ask,
        now: u64,
    ) -> Result<String, String> {
        let from = self.hub.token_of(id, token)?;
        if from.routine.is_some() {
            return Err("NOT_HERE: a routine's own run can't make routines".to_owned());
        }
        let outside = ask.github.is_some() || ask.webhook.is_some() || ask.mail;
        if outside && self.hooks.is_none() {
            return Err("NO_HOOKS: [hooks] isn't set up on this Mac".to_owned());
        }
        if ask.mail && !self.gets_mail(&from.profile) {
            return Err(
                "BAD_TRIGGER: mail arrives only at a persona's catch-all inbox, and it is off"
                    .to_owned(),
            );
        }
        if outside || ask.script.is_some() {
            self.propose(id, ask, from, now)?;
            return Ok(
                "Proposed. Nothing is saved until the owner approves the card in this chat."
                    .to_owned(),
            );
        }
        let r = self.make(id, ask, &from, now)?;
        Ok(format!(
            "Made routine {}. The owner sees it in this chat and can change it in Settings › routines; stop_routine ends it.",
            r.id
        ))
    }

    fn propose(self: &Arc<Self>, id: &str, ask: Ask, from: Thread, now: u64) -> Result<(), String> {
        let list = self.list()?;
        let r = Routine::make(&list, ask.clone(), &from, (now, self.offset(now)))?;
        let kind = match r.script.as_ref().map(|s| s.mode) {
            Some(Mode::Post) => ", a script that posts its output",
            Some(Mode::Wake) => ", a script that wakes the agent when it fails",
            None => "",
        };
        let tool = format!(
            "save routine {}: {}, {}{kind}",
            r.name,
            self.when(&r, now),
            placed(&r.place)
        );
        let runner = Arc::downgrade(self);
        let save = Box::new(move || {
            let runner = runner.upgrade().ok_or("cooee is stopping")?;
            let now = super::now();
            let offset = runner.offset(now);
            let saved = runner.change(|b| {
                let r = Routine::make(&b.routines, ask, &from, (now, offset))?;
                b.routines.push(r.clone());
                Ok(r)
            });
            saved.map(|r| format!("saved routine {}", r.name))
        });
        let shown = r.script.map_or(r.prompt, |s| s.run);
        self.hub.propose_later(id, (tool, shown), save)
    }

    /// Makes routine `ask` of thread `id`'s agent (`from`) at `now`, and says so in the chat.
    pub fn make(&self, id: &str, ask: Ask, from: &Thread, now: u64) -> Result<Routine, String> {
        let r = self.change(|b| {
            let r = Routine::make(&b.routines, ask, from, (now, self.offset(now)))?;
            b.routines.push(r.clone());
            Ok(r)
        })?;
        let body = Body::Routine {
            routine: r.id.clone(),
            name: r.name.clone(),
            when: self.when(&r, now),
            place: placed(&r.place).to_owned(),
        };
        self.hub.say(id, body)?;
        Ok(r)
    }

    /// Settings › routines' edit of routine `id`.
    pub fn edit(&self, id: &str, e: Edit, now: u64) -> Result<Routine, String> {
        self.change(|b| {
            let r = b.routines.iter_mut().find(|r| r.id == id);
            let r = r.ok_or_else(|| format!("no routine {id}"))?;
            let was = r.clone();
            r.edit(e, now)?;
            let resumed = was.paused.is_some() && r.paused.is_none();
            if resumed || was.prompt != r.prompt || was.trigger != r.trigger {
                self.fresh(r);
            }
            Ok(r.clone())
        })
    }

    /// The routines of persona `persona`: those that run in a chat of its own or a seat in a group, or start new threads with it.
    pub fn of(&self, persona: &str) -> Result<Vec<Routine>, String> {
        let all = self.list()?.into_iter();
        Ok(all.filter(|r| self.persona(r) == persona).collect())
    }

    /// Deletes routine `id`; the threads it ran in stay.
    pub fn delete(&self, id: &str) -> Result<(), String> {
        self.drop_all(&[id.to_owned()])
    }

    /// Deletes all of persona `persona`'s routines ([`Runner::of`]) in one change: all go, or none.
    pub fn delete_of(&self, persona: &str) -> Result<(), String> {
        let ids: Vec<String> = self.of(persona)?.into_iter().map(|r| r.id).collect();
        self.drop_all(&ids)
    }

    fn drop_all(&self, ids: &[String]) -> Result<(), String> {
        let gone: Vec<Routine> = self.change(|b| {
            let gone = b.routines.extract_if(.., |r| ids.contains(&r.id));
            Ok(gone.collect())
        })?;
        for r in &gone {
            self.forget(r);
            self.drop_key(r);
        }
        Ok(())
    }

    /// The time now, for a run started from a card.
    #[must_use]
    pub fn now(&self) -> u64 {
        now()
    }
}

pub(super) const fn placed(p: &Place) -> &'static str {
    match p {
        Place::Chat { .. } => "in this chat",
        Place::NewThread { .. } => "each run a new thread",
    }
}
