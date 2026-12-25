use super::{Schedule, parse_local};
use crate::api::{Happening, Repeat, RoutineDraft, RoutineFault, RoutineField, Weekday};

const NAME: usize = 60;
const EVENTS: usize = 8;

fn clock(text: &str) -> Option<(u8, u8)> {
    let (h, m) = text.trim().split_once(':')?;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !digits(h) || !digits(m) || m.len() != 2 {
        return None;
    }
    let (h, m) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

impl RoutineDraft {
    /// The hours between runs a few-hourly routine may pick.
    pub const HOURS: [u8; 7] = [1, 2, 3, 4, 6, 8, 12];

    /// A new routine of persona `agent`, on day `today` (`YYYY-MM-DD`).
    #[must_use]
    pub fn blank(agent: String, today: String) -> Self {
        Self {
            agent,
            time: "9:00".to_owned(),
            days: vec![Weekday::Mon],
            date: today,
            hours: 4,
            ..Self::default()
        }
    }

    /// What is wrong with a routine's `name`, if anything.
    #[must_use]
    pub fn name_fault(name: &str) -> Option<RoutineFault> {
        let fits = (1..=NAME).contains(&name.trim().chars().count());
        let why = format!("A name is 1 to {NAME} characters.");
        (!fits).then(|| RoutineField::Name.fault(why))
    }

    /// What is wrong with a routine's `prompt`, if anything.
    #[must_use]
    pub fn prompt_fault(prompt: &str) -> Option<RoutineFault> {
        let why = if prompt.trim().is_empty() {
            "Say what to do."
        } else if prompt
            .rsplit_once("{{")
            .is_some_and(|p| !p.1.contains("}}"))
        {
            "Close each {{ with }}."
        } else {
            return None;
        };
        Some(RoutineField::Prompt.fault(why))
    }

    /// Every wrong value but a time gone by, which only the Mac's clock can tell.
    #[must_use]
    pub fn faults(&self) -> Vec<RoutineFault> {
        let runs = match self.event {
            None => self.schedule_faults(),
            Some(Happening::Github) => self.github_faults(),
            Some(Happening::Webhook | Happening::Mail) => Vec::new(),
        };
        let prompt = Self::prompt_fault(&self.prompt).filter(|_| !self.script);
        let name = Self::name_fault(&self.name);
        name.into_iter().chain(runs).chain(prompt).collect()
    }

    fn schedule_faults(&self) -> Vec<RoutineFault> {
        if self.repeat == Repeat::Custom {
            let bad = Schedule::parse(&self.cron).err();
            return bad.iter().map(|e| RoutineFault::read(e)).collect();
        }
        let mut faults = Vec::new();
        match self.repeat {
            Repeat::Weekly if self.days.is_empty() => {
                faults.push(RoutineField::Days.fault("Pick at least one day."));
            }
            Repeat::Once if self.day().is_none() => {
                faults.push(RoutineField::Date.fault("Write the date like 2026-12-31."));
            }
            Repeat::EveryFewHours if !Self::HOURS.contains(&self.hours) => {
                faults.push(RoutineField::Repeat.fault("Pick how many hours between runs."));
            }
            _ => {}
        }
        if clock(&self.time).is_none() {
            faults.push(RoutineField::Time.fault("Write the time like 7:30."));
        }
        faults
    }

    fn github_faults(&self) -> Vec<RoutineFault> {
        let word = |w: &str| !w.is_empty() && !w.contains(['/', ' ']);
        let repo = self.repo.trim().split_once('/');
        let repo = repo.is_some_and(|(owner, name)| word(owner) && word(name));
        let events = self.event_names();
        let events = (1..=EVENTS).contains(&events.len()) && events.iter().all(|e| word(e));
        let repo = (!repo).then(|| RoutineField::Repo.fault("Write it like owner/name."));
        let why = format!("Write 1 to {EVENTS} events, like pull_request.opened, push.");
        let events = (!events).then(|| RoutineField::Events.fault(why));
        repo.into_iter().chain(events).collect()
    }

    /// Its GitHub events, each once.
    #[must_use]
    pub fn event_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        let split = self.events.split([',', '\n', ' ']).map(str::trim);
        for name in split.filter(|n| !n.is_empty()) {
            if !names.iter().any(|n| n == name) {
                names.push(name.to_owned());
            }
        }
        names
    }

    fn day(&self) -> Option<(u8, u8)> {
        let date = self.date.trim();
        parse_local(&format!("{date} 00:00"), 0)?;
        let mut parts = date.split('-').skip(1).map(str::parse::<u8>);
        Some((parts.next()?.ok()?, parts.next()?.ok()?))
    }

    pub(super) fn cron_text(&self) -> Option<String> {
        if self.repeat == Repeat::Custom {
            let words: Vec<&str> = self.cron.split_whitespace().collect();
            return Some(words.join(" "));
        }
        let (h, m) = clock(&self.time)?;
        Some(match self.repeat {
            Repeat::Weekly => {
                let days = Weekday::ALL.iter().filter(|d| self.days.contains(d));
                let days: Vec<String> = days.map(|d| d.cron().to_string()).collect();
                format!("{m} {h} * * {}", days.join(","))
            }
            Repeat::EveryFewHours => format!("{m} {h}-23/{} * * *", self.hours),
            Repeat::Once => {
                let (month, day) = self.day()?;
                format!("{m} {h} {day} {month} *")
            }
            Repeat::EveryDay | Repeat::Custom => format!("{m} {h} * * *"),
        })
    }

    /// Its schedule, and when a once one ends (its one run is before it), at `now` on UTC offset `offset_min` minutes.
    pub fn schedule(
        &self,
        now: u64,
        offset_min: i32,
    ) -> Result<(Schedule, Option<u64>), RoutineFault> {
        if let Some(fault) = self.schedule_faults().into_iter().next() {
            return Err(fault);
        }
        let ends = if self.repeat == Repeat::Once {
            let (h, m) = clock(&self.time).unwrap_or_default();
            let at = parse_local(&format!("{} {h:02}:{m:02}", self.date.trim()), offset_min);
            let at = at.filter(|at| *at > now);
            Some(at.ok_or_else(|| RoutineField::Date.fault("Pick a time later than now."))?)
        } else {
            None
        };
        let cron = self.cron_text().unwrap_or_default();
        let schedule = Schedule::parse(&cron).map_err(|e| RoutineFault::read(&e))?;
        Ok((schedule, ends.map(|at| at.saturating_add(60_000))))
    }

    /// Whether `other` runs at the same times or on the same events.
    #[must_use]
    pub fn runs_like(&self, other: &Self) -> bool {
        let once = |d: &Self| (d.repeat == Repeat::Once).then(|| d.date.trim().to_owned());
        self.event == other.event
            && match self.event {
                Some(Happening::Webhook | Happening::Mail) => true,
                Some(Happening::Github) => {
                    self.repo.trim().eq_ignore_ascii_case(other.repo.trim())
                        && self.event_names() == other.event_names()
                }
                None => {
                    let cron = self.cron_text();
                    cron.is_some() && cron == other.cron_text() && once(self) == once(other)
                }
            }
    }
}

#[cfg(test)]
mod tests;
