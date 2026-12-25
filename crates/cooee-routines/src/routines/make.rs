use super::{
    Ask, Cap, Delivery, Edit, Fields, HOUR, MAX, Mark, Mode, Paused, Place, RATE, Routine,
    Schedule, Script, Skip, Streak, Trigger, Turns, Who, end,
};
use crate::{Thread, api::RoutineDraft};

impl Place {
    pub(super) fn asked(place: &str, from: &Thread) -> Result<Self, String> {
        Ok(match place {
            "" | "chat" => Self::Chat {
                thread: from.id.clone(),
            },
            "new_thread" => Self::NewThread {
                who: Who {
                    agent: from.agent.clone(),
                    account: from.account.clone(),
                    profile: from.profile.clone(),
                    folder: from.folder.clone().unwrap_or_default(),
                    model: from.model.clone(),
                    effort: from.effort.clone(),
                },
            },
            p => return Err(format!("BAD_PLACE: {p:?} is neither chat nor new_thread")),
        })
    }
}

impl Routine {
    /// The routine `ask` says, made by thread `from`'s agent at `now` (in UTC offset `offset_min`), among `list`.
    pub fn make(
        list: &[Self],
        ask: Ask,
        from: &Thread,
        (now, offset_min): (u64, i32),
    ) -> Result<Self, String> {
        let id = Self::next_id(list, now)?;
        let ends_at = end::ends_at(ask.until.as_deref(), (now, offset_min))?;
        let place = Place::asked(&ask.place, from)?;
        let trigger = match (ask.when, ask.github, ask.webhook, ask.mail) {
            (Some(w), None, None, false) => Trigger::Schedule(Schedule::parse(&w)?),
            (None, Some(g), None, false) => Trigger::Github(g.checked()?),
            (None, None, Some(h), false) => Trigger::Webhook(h.checked()?),
            (None, None, None, true) if !from.profile.is_empty() => {
                Trigger::Mail(from.profile.clone())
            }
            _ => {
                return Err(
                    "BAD_TRIGGER: give one of when, github, webhook or mail (a persona's chat)"
                        .to_owned(),
                );
            }
        };
        let script = ask.script.map(Script::checked).transpose()?;
        let mut r = Self {
            place,
            script,
            ends_at,
            ..Self::blank(id, trigger, &from.id, now)
        };
        r.edit(
            Edit {
                name: Some(ask.name),
                prompt: r.script.is_none().then_some(ask.prompt),
                ..Edit::default()
            },
            now,
        )?;
        Ok(r)
    }

    pub(super) fn next_id(list: &[Self], now: u64) -> Result<String, String> {
        if list.len() >= MAX {
            return Err(format!("TOO_MANY: there are {MAX} routines already"));
        }
        let mut stamp = now;
        while list.iter().any(|r| r.id == format!("r-{stamp}")) {
            stamp += 1;
        }
        Ok(format!("r-{stamp}"))
    }

    pub(super) fn blank(id: String, trigger: Trigger, thread: &str, now: u64) -> Self {
        Self {
            id,
            name: String::new(),
            trigger,
            place: Place::Chat {
                thread: thread.to_owned(),
            },
            prompt: String::new(),
            script: None,
            paused: None,
            ends_at: None,
            per_day: None,
            made_in: thread.to_owned(),
            made_at: now,
            last_due: 0,
            last_run: None,
            runs: Vec::new(),
            recent: Vec::new(),
            heard: None,
            silent: false,
            streak: Streak::default(),
        }
    }

    /// Changes what `e` gives; a new schedule runs from `now` on.
    pub fn edit(&mut self, e: Edit, now: u64) -> Result<(), String> {
        let name = e.name.map(|n| n.trim().to_owned());
        let prompt = e.prompt.map(|p| p.trim().to_owned());
        let wrong = name.as_deref().and_then(RoutineDraft::name_fault);
        if let Some(fault) = wrong.or_else(|| RoutineDraft::prompt_fault(prompt.as_deref()?)) {
            return Err(fault.to_string());
        }
        let trigger = e.when.map(|w| Schedule::parse(&w)).transpose()?;
        let per_day = match e.per_day.as_deref().map(str::trim) {
            Some(_) if self.turns() == Turns::Never => {
                return Err("BAD_CAP: a script that only posts runs no agent".to_owned());
            }
            Some("") => Some(None),
            Some(n) => Some(Some(Cap::parse(n)?)),
            None => None,
        };
        self.per_day = per_day.unwrap_or(self.per_day);
        if let Some(t) = trigger
            .map(Trigger::Schedule)
            .filter(|t| *t != self.trigger)
        {
            self.trigger = t;
            self.last_due = now;
        }
        self.name = name.unwrap_or_else(|| self.name.clone());
        self.prompt = prompt.unwrap_or_else(|| self.prompt.clone());
        match e.paused {
            Some(true) => self.paused = Some(Paused::Owner),
            Some(false) => {
                self.paused = None;
                self.streak = Streak::default();
                self.ends_at = self.ends_at.filter(|at| *at > now);
            }
            None => {}
        }
        Ok(())
    }

    /// When a run of it is an agent turn.
    #[must_use]
    pub fn turns(&self) -> Turns {
        match self.script.as_ref().map(|s| s.mode) {
            None => Turns::Always,
            Some(Mode::Wake) => Turns::OnWake,
            Some(Mode::Post) => Turns::Never,
        }
    }

    /// Its cap: its own, else `default`, else [`Cap::DEFAULT`].
    #[must_use]
    pub fn cap(&self, default: Option<Cap>) -> Cap {
        self.per_day.or(default).unwrap_or(Cap::DEFAULT)
    }

    /// What the list and the chat show it as.
    #[must_use]
    pub fn mark(&self) -> Mark {
        Mark {
            id: self.id.clone(),
            name: self.name.clone(),
        }
    }

    /// Its trigger in words.
    #[must_use]
    pub fn when(&self) -> String {
        match &self.trigger {
            Trigger::Schedule(s) => s.describe(),
            Trigger::Github(g) => format!("on {} in {}", g.events.join(", "), g.repo),
            Trigger::Webhook(h) => h.describe(),
            Trigger::Mail(p) => format!("when mail arrives at {p}"),
        }
    }

    /// The due time to run at `now` (ms, in UTC offset `offset_min`): the newest one past both its last run and its making, so missed ones run once, late.
    #[must_use]
    pub fn due(&self, now: u64, offset_min: i32) -> Option<u64> {
        let Trigger::Schedule(s) = &self.trigger else {
            return None;
        };
        s.latest(now, offset_min)
            .filter(|due| *due > self.last_due.max(self.made_at))
    }

    /// The key of its run for a due time or a delivery's guid: the hub's `random_id`, so a run again adopts the first.
    #[must_use]
    pub fn key(&self, at: impl std::fmt::Display) -> String {
        format!("routine-{}-{at}", self.id)
    }

    /// The prompt, each `{{path}}` filled: `due` (local `YYYY-MM-DD HH:MM`), `event`, `repo`, or a dotted path into the event's payload (`pull_request.title`), each at most 2,000 characters, a payload's quoted as untrusted; then a POST's untrusted body.
    #[must_use]
    pub fn text(&self, f: &Fields) -> String {
        let (mut out, mut rest, mut quoted) = (String::new(), self.prompt.as_str(), false);
        while let Some((before, after)) = rest.split_once("{{") {
            let Some((path, tail)) = after.split_once("}}") else {
                break;
            };
            let value = f.get(path.trim());
            let mut shown: String = value.chars().take(2000).collect();
            if value.chars().nth(2000).is_some() {
                shown.push('…');
            }
            out.push_str(before);
            if f.untrusted(path.trim()) {
                quoted = true;
                out.push_str(&serde_json::Value::String(shown).to_string());
            } else {
                out.push_str(&shown);
            }
            rest = tail;
        }
        out + rest + &f.data(quoted)
    }

    /// Whether delivery `d` is one of its events: its repo, one of its events and every `match`.
    #[must_use]
    pub fn matches(&self, d: &Delivery) -> bool {
        let Trigger::Github(g) = &self.trigger else {
            return false;
        };
        let event = d.event();
        g.repo.eq_ignore_ascii_case(d.repo())
            && g.events.iter().any(|e| *e == d.event || *e == event)
            && g.r#match.iter().all(|(path, v)| d.at(path) == *v)
    }

    /// Whether an event may run it at `now`: not paused or ended and under [`RATE`] in the hour; a run is counted.
    pub fn admit(&mut self, now: u64) -> Result<(), Skip> {
        self.end(now);
        if self.paused.is_some() {
            return Err(Skip::Paused);
        }
        self.recent.retain(|t| now.saturating_sub(*t) < HOUR);
        if self.recent.len() >= RATE {
            return Err(Skip::Rate);
        }
        self.recent.push(now);
        Ok(())
    }
}
