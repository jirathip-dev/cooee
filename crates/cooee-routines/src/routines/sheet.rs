use super::{Mode, Outcome, Past, RUNS, Routine, Run, Trigger, Webhook, Went, local};
use crate::api::{Happening, PastRun, RoutineDraft, paused_text};
use cooee_proto::Clock;

impl Run {
    /// It as a past run; none for one that was skipped.
    #[must_use]
    pub fn past(&self) -> Option<Past> {
        let (thread, went) = match &self.outcome {
            Outcome::Ran { thread, broke } => {
                let broke = broke.clone().map(|why| Went::Failed { why });
                (thread.clone(), broke.unwrap_or(Went::Running))
            }
            Outcome::Failed { why } => (String::new(), Went::Failed { why: why.clone() }),
            Outcome::Skipped { .. } => return None,
        };
        Some(Past {
            at: self.at,
            key: self.key.clone(),
            thread,
            went,
        })
    }
}

impl Past {
    /// Its row in the sheet, at `clock`.
    #[must_use]
    pub fn row(&self, clock: Clock) -> PastRun {
        let said = match &self.went {
            Went::Running => "Running".to_owned(),
            Went::Done => "Done".to_owned(),
            Went::Failed { why } => format!("Failed: {}", why.trim().trim_end_matches('.')),
        };
        PastRun {
            when: clock.divider(self.at),
            said,
            failed: matches!(self.went, Went::Failed { .. }),
        }
    }
}

impl Routine {
    pub(super) fn ran(&mut self, run: &Run) {
        let Some(mut past) = run.past() else {
            return;
        };
        let posts = self.script.as_ref().is_some_and(|s| s.mode == Mode::Post);
        if posts && past.went == Went::Running {
            past.went = Went::Done;
        }
        self.runs.retain(|p| p.key != past.key);
        self.runs.insert(0, past);
        self.runs.truncate(RUNS);
    }

    /// What the owner may change of it, as the sheet shows it for persona `agent`.
    #[must_use]
    pub fn draft(&self, agent: String, clock: Clock) -> RoutineDraft {
        let today = local(clock.now_ms, clock.offset_min);
        let today = today.split(' ').next().unwrap_or_default().to_owned();
        let script = self.script.as_ref().map(|s| s.run.clone());
        let mut d = RoutineDraft {
            name: self.name.clone(),
            script: script.is_some(),
            prompt: script.unwrap_or_else(|| self.prompt.clone()),
            ..RoutineDraft::blank(agent, today)
        };
        match &self.trigger {
            Trigger::Schedule(s) => d.read_schedule(s, self.ends_at, clock.offset_min),
            Trigger::Github(g) => {
                d.event = Some(Happening::Github);
                d.repo.clone_from(&g.repo);
                d.events = g.events.join(", ");
            }
            Trigger::Webhook(_) => d.event = Some(Happening::Webhook),
            Trigger::Mail(_) => d.event = Some(Happening::Mail),
        }
        d
    }

    pub(super) fn upcoming(&self, clock: Clock) -> String {
        if let Some(why) = &self.paused {
            return paused_text(why);
        }
        let Trigger::Schedule(s) = &self.trigger else {
            let says = self.draft(String::new(), clock).says();
            let mut chars = says.chars();
            let first = chars.next().map(|c| c.to_ascii_lowercase());
            return format!("runs {}{}", first.unwrap_or_default(), chars.as_str());
        };
        let next = s.next(clock.now_ms, clock.offset_min);
        let next = next.filter(|at| self.ends_at.is_none_or(|end| *at < end));
        next.map_or_else(
            || "no more runs".to_owned(),
            |at| format!("next run {}", clock.ahead(at)),
        )
    }
}

impl Webhook {
    pub(super) fn own_key(id: &str) -> String {
        format!("ROUTINE_{}", id.trim_start_matches("r-"))
    }
}
