//! A heartbeat run (#498, #897): its prompt, its outcome's stall count, its keep-running card and its row in Settings › routines.

use std::sync::Arc;

use crate::api::RoutineRow;

use super::{Host, Runner};
use crate::{
    Body,
    agents::{self, BEAT, HEARTBEAT, Heartbeat},
    history,
    routines::{End, Ended, FAILS, Paused, Streak, UNREAD, local},
};

impl<H: Host> Runner<H> {
    pub(super) fn beat_ran(
        &self,
        p: &agents::Agent,
        key: &str,
        ran: Result<&String, &String>,
        last: Option<&str>,
    ) -> Result<(), String> {
        let stalled = history::watermark(&self.data, key, |w| {
            if let (Ok(thread), Some(b)) = (ran, w.last.as_mut()) {
                b.thread.clone_from(thread);
            }
            let by = w.streak.ran(ran.is_err())?;
            w.paused = Some(Paused::Stalled { by });
            Some(())
        })
        .map_err(|e| e.to_string())?;
        if let (Some(()), Some(thread), Err(e)) = (stalled, last, ran) {
            let text = format!(
                "Paused {}'s heartbeat: its last {FAILS} runs failed ({e}). Resume it in Settings › routines.",
                p.name
            );
            self.hub.say(thread, Body::Note { text })?;
        }
        ran.map(drop).map_err(Clone::clone)
    }

    pub(super) fn ask_keep_beat(self: &Arc<Self>, p: &agents::Agent, thread: &str) {
        let runner = Arc::downgrade(self);
        let id = p.id.clone();
        let then = Box::new(move |option: &str| {
            let runner = runner.upgrade().ok_or("cooee is stopping")?;
            runner.keep_beat(&id, option == "keep", super::now())
        });
        let what = format!(
            "{}'s heartbeat: its last {UNREAD} results went unread. Keep running?",
            p.name
        );
        if let Err(e) = self.hub.ask_keep(thread, what, then) {
            crate::note!("cooee: routines: {HEARTBEAT}-{}: {e}", p.id);
        }
    }

    /// The owner's answer to persona `persona`'s heartbeat keep-running card: `keep` starts its counts over; else it ends now.
    pub fn keep_beat(&self, persona: &str, keep: bool, now: u64) -> Result<String, String> {
        let key = format!("{HEARTBEAT}-{persona}");
        history::watermark(&self.data, &key, |w| {
            w.streak = Streak::default();
            w.paused = (!keep).then_some(Paused::Ended(Ended {
                at: now,
                by: End::Owner,
            }));
        })
        .map_err(|e| e.to_string())?;
        Ok(if keep { "kept running" } else { "stopped" }.to_owned())
    }

    /// Each persona whose heartbeat is on but paused, and why.
    #[must_use]
    pub fn paused_beats(&self) -> Vec<(agents::Agent, Paused)> {
        let all = agents::list(self.config.as_deref(), &self.data).into_iter();
        let on = all.filter(|p| p.heartbeat.as_ref().is_some_and(|h| h.on));
        on.filter_map(|p| {
            let key = format!("{HEARTBEAT}-{}", p.id);
            let paused = history::watermark(&self.data, &key, |w| w.paused.clone());
            paused.ok().flatten().map(|why| (p, why))
        })
        .collect()
    }

    pub(super) fn run_beat(
        &self,
        p: &agents::Agent,
        h: &Heartbeat,
        news: &str,
        run: String,
    ) -> Result<String, String> {
        let home = self
            .config
            .as_deref()
            .and_then(|c| agents::home(c, &p.id).ok());
        let rule = home.as_ref().map_or_default(agents::notify);
        let rule = if rule.is_empty() {
            "none, so stay silent"
        } else {
            &rule
        };
        let text =
            format!("{BEAT}\n\nThe owner's notify rule: {rule}\n\nNew since the last run:\n{news}");
        let mark = (HEARTBEAT, "Heartbeat");
        self.as_persona(p, (&h.model, &h.effort), mark, (&text, run), Some("ask"))
    }

    /// Persona `persona`'s heartbeat as Settings › routines lists it at `now`: its schedule, whether it runs, and its last run.
    #[must_use]
    pub fn beat(&self, persona: &str, now: u64) -> Option<RoutineRow> {
        let p = agents::find(self.config.as_deref(), &self.data, persona).ok()?;
        let h = p.heartbeat?;
        let key = format!("{HEARTBEAT}-{}", p.id);
        let (last, paused) =
            history::watermark(&self.data, &key, |w| (w.last.clone(), w.paused.is_some())).ok()?;
        let offset = self.offset(now);
        let next = last.map_or_else(
            || "no run yet".to_owned(),
            |b| {
                let why = match (b.pushed, b.why.as_str()) {
                    (true, _) => "pushed".to_owned(),
                    (false, "") => "running".to_owned(),
                    (false, why) => format!("silent: {why}"),
                };
                format!("last run {}: read {} · {why}", local(b.at, offset), b.read)
            },
        );
        let when = h.schedule().map_or_default(|s| s.describe());
        Some(RoutineRow {
            id: HEARTBEAT.to_owned(),
            name: "Heartbeat".to_owned(),
            when,
            on: h.on && !paused,
            url: None,
            next: Some(next),
        })
    }
}
