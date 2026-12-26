use cooee_proto::Clock;

use super::{Host, Runner, book::placed};
use crate::{
    Body, Thread,
    api::{Happening, Repeat, RoutineDraft, RoutineField, RoutineSave, RoutineSheet},
    routines::{Edit, Github, Place, Routine, Trigger, Webhook, Went},
};

type Runs = (Trigger, Option<u64>);

fn checked(d: &RoutineDraft) -> Result<(), String> {
    let fault = d.faults().into_iter().next();
    fault.map_or(Ok(()), |f| Err(f.to_string()))
}

fn once(d: &RoutineDraft) -> bool {
    d.event.is_none() && d.repeat == Repeat::Once
}

impl<H: Host> Runner<H> {
    fn clock(&self, now: u64) -> Clock {
        Clock {
            now_ms: now,
            offset_min: self.offset(now),
        }
    }

    pub(super) fn persona(&self, r: &Routine) -> String {
        match &r.place {
            Place::Chat { thread } => self.hub.thread(thread).map(|t| t.profile),
            Place::NewThread { who } => Ok(who.profile.clone()),
        }
        .unwrap_or_default()
    }

    fn offers(&self, persona: &str) -> Vec<Happening> {
        if self.hooks.is_none() {
            return Vec::new();
        }
        let mail = self.gets_mail(persona).then_some(Happening::Mail);
        let always = [Happening::Webhook, Happening::Github];
        always.into_iter().chain(mail).collect()
    }

    pub(super) fn gets_mail(&self, persona: &str) -> bool {
        let inbox = self.hub.inbox(persona);
        inbox.is_some_and(|m| m.on && !m.hook.is_empty())
    }

    /// When routine `r` runs, in the words its bot's panel shows.
    #[must_use]
    pub fn says(&self, r: &Routine, now: u64) -> String {
        let clock = self.clock(now);
        let d = r.draft(String::new(), clock);
        let until = r.until(clock.offset_min);
        if until.is_empty() || once(&d) {
            d.says()
        } else {
            format!("{} · {until}", d.says())
        }
    }

    /// The sheet of a new routine for persona `persona`.
    #[must_use]
    pub fn blank(&self, persona: &str, now: u64) -> RoutineSheet {
        let today = crate::routines::local(now, self.offset(now));
        let today = today.split(' ').next().unwrap_or_default().to_owned();
        RoutineSheet {
            draft: RoutineDraft::blank(persona.to_owned(), today),
            on: true,
            next: "new routine".to_owned(),
            offers: self.offers(persona),
            ..RoutineSheet::default()
        }
    }

    /// The sheet of routine `id`.
    pub fn sheet(&self, id: &str, now: u64) -> Result<RoutineSheet, String> {
        let r = self.list()?.into_iter().find(|r| r.id == id);
        let r = r.ok_or_else(|| format!("no routine {id}"))?;
        Ok(self.shown(r, now))
    }

    fn shown(&self, mut r: Routine, now: u64) -> RoutineSheet {
        self.settle(std::slice::from_mut(&mut r));
        let (clock, persona) = (self.clock(now), self.persona(&r));
        RoutineSheet {
            on: r.paused.is_none(),
            next: r.upcoming(clock),
            runs: r.runs.iter().map(|p| p.row(clock)).collect(),
            url: self.url(&r),
            offers: self.offers(&persona),
            draft: r.draft(persona, clock),
            id: r.id,
        }
    }

    pub(super) fn settle(&self, routines: &mut [Routine]) -> bool {
        let mut settled = false;
        let runs = routines.iter_mut().flat_map(|r| &mut r.runs);
        for past in runs.filter(|p| p.went == Went::Running) {
            past.went = self.hub.went(&past.thread, &past.key);
            settled |= past.went != Went::Running;
        }
        settled
    }

    /// The owner's new routine `d`, made in thread `from` (its persona's agent, account and model): each run starts a new thread, and the chat gets its line.
    pub fn add(
        &self,
        mut d: RoutineDraft,
        from: &Thread,
        now: u64,
    ) -> Result<RoutineSheet, String> {
        d.script = false;
        checked(&d)?;
        let r = self.change(|b| {
            let id = Routine::next_id(&b.routines, now)?;
            let place = Place::asked("new_thread", from)?;
            let (trigger, ends_at) = self.runs_on(&d, (&id, &from.profile), None, now)?;
            let r = Routine {
                name: d.name.trim().to_owned(),
                prompt: d.prompt.trim().to_owned(),
                place,
                ends_at,
                ..Routine::blank(id, trigger, &from.id, now)
            };
            b.routines.push(r.clone());
            Ok(r)
        })?;
        let line = Body::Routine {
            routine: r.id.clone(),
            name: r.name.clone(),
            when: self.says(&r, now),
            place: placed(&r.place).to_owned(),
        };
        if let Err(e) = self.hub.say(&from.id, line) {
            crate::note!("cooee: routines: {}: {e}", r.id);
        }
        Ok(self.shown(r, now))
    }

    /// Saves routine `id` as the sheet has it: what it runs on starts over only when that changed.
    pub fn save(&self, id: &str, save: RoutineSave, now: u64) -> Result<RoutineSheet, String> {
        let (mut d, clock) = (save.draft, self.clock(now));
        let (was, r) = self.change(|b| {
            let r = b.routines.iter_mut().find(|r| r.id == id);
            let r = r.ok_or_else(|| format!("no routine {id}"))?;
            d.script = r.script.is_some();
            checked(&d)?;
            let was = r.clone();
            let resumed = save.on && was.paused.is_some();
            let had = was.draft(String::new(), clock);
            let unmoved = had.runs_like(&d) && !(resumed && once(&d));
            let runs = if unmoved {
                None
            } else {
                Some(self.runs_on(&d, (id, &self.persona(r)), Some(&was.trigger), now)?)
            };
            let paused = (save.on != was.paused.is_none()).then_some(!save.on);
            let edit = Edit {
                name: Some(d.name),
                prompt: (!d.script).then_some(d.prompt),
                paused,
                ..Edit::default()
            };
            r.edit(edit, now)?;
            if let Some((trigger, ends_at)) = runs {
                let kept = r.ends_at.filter(|_| !once(&had));
                (r.trigger, r.ends_at, r.last_due) = (trigger, ends_at.or(kept), now);
            }
            if resumed || was.prompt != r.prompt || was.trigger != r.trigger {
                self.fresh(r);
            }
            Ok((was, r.clone()))
        })?;
        if was.trigger != r.trigger {
            self.drop_key(&was);
        }
        Ok(self.shown(r, now))
    }

    fn runs_on(
        &self,
        d: &RoutineDraft,
        (id, persona): (&str, &str),
        was: Option<&Trigger>,
        now: u64,
    ) -> Result<Runs, String> {
        let Some(event) = d.event else {
            let runs = d.schedule(now, self.offset(now));
            let (schedule, ends_at) = runs.map_err(|f| f.to_string())?;
            return Ok((Trigger::Schedule(schedule), ends_at));
        };
        let refused = |why: &str| Err(RoutineField::Event.fault(why).to_string());
        if self.hooks.is_none() {
            return refused(
                "Nothing outside can reach this Mac yet: set up [hooks] in its config.",
            );
        }
        let trigger = match event {
            Happening::Github => {
                let kept = match was {
                    Some(Trigger::Github(g)) => g.r#match.clone(),
                    _ => std::collections::BTreeMap::default(),
                };
                let github = Github {
                    repo: d.repo.trim().to_owned(),
                    events: d.event_names(),
                    r#match: kept,
                };
                Trigger::Github(github.checked()?)
            }
            Happening::Webhook => {
                let secret = Webhook::own_key(id);
                self.new_key(&secret)?;
                Trigger::Webhook(Webhook {
                    secret,
                    silence: None,
                })
            }
            Happening::Mail if self.gets_mail(persona) => Trigger::Mail(persona.to_owned()),
            Happening::Mail => return refused("This bot has no inbox that takes mail."),
        };
        Ok((trigger, None))
    }

    fn new_key(&self, name: &str) -> Result<(), String> {
        let key = cooee_base::random(32).map(|b| cooee_base::hex(&b));
        let saved = key.and_then(|key| (self.vault.set)(&self.data, name, &key));
        saved.map_err(|e| {
            let why = format!("Its key couldn't be saved: {e}.");
            RoutineField::Event.fault(why).to_string()
        })
    }

    pub(super) fn drop_key(&self, r: &Routine) {
        let Trigger::Webhook(h) = &r.trigger else {
            return;
        };
        if h.secret == Webhook::own_key(&r.id)
            && let Err(e) = (self.vault.remove)(&self.data, &h.secret)
        {
            crate::note!("cooee: routines: {}: {e}", h.secret);
        }
    }

    /// The key webhook routine `id`'s sender signs with, when cooee made it: a secret the owner named needs Face ID, in `POST /secrets/view`.
    pub fn key(&self, id: &str) -> Result<String, String> {
        let r = self.list()?.into_iter().find(|r| r.id == id);
        let Some(Trigger::Webhook(h)) = r.map(|r| r.trigger) else {
            return Err(format!("no webhook routine {id}"));
        };
        if h.secret != Webhook::own_key(id) {
            return Err(format!(
                "Its key is your own secret {}. Cooee shows only the keys it made.",
                h.secret
            ));
        }
        let key = (self.vault.get)(&self.data, &h.secret).map_err(|e| e.to_string())?;
        key.ok_or_else(|| "Its key is gone. Delete this routine and make it again.".to_owned())
    }
}
