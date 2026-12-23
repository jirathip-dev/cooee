//! The built-in routines every persona has: its consolidation (#219) and its heartbeat (#498), run as the persona on its provider's cheapest model unless it names one.

use std::{path::PathBuf, sync::Arc};

use super::{Host, Launch, Runner};
use crate::{
    agents::{self, CONSOLIDATE, CONSOLIDATION, HEARTBEAT, Heartbeat},
    history::{self, Beat, Watermark},
    routines::{Cap, Change, Mark, Paused, Who, day},
};

pub(super) struct BeatRead {
    pub(super) before: Watermark,
    pub(super) news: Result<Option<(String, u64)>, String>,
    pub(super) unread: bool,
}

/// What the heartbeat picked: the news to read, its run's key and the thread of its last run.
type Pick = Option<(String, String, Option<String>)>;

fn beat(at: u64, run: &str, text: &str) -> Beat {
    let (lines, chars) = (text.lines().count(), text.chars().count());
    Beat {
        at,
        run: run.to_owned(),
        read: format!("{lines} new lines, {chars} characters"),
        ..Beat::default()
    }
}

/// Whether the heartbeat at `due` runs, on watermark `w` as `read` left it: its news and run, or none; a thread to
/// ask in when its unread streak paused it.
fn pick(
    w: &mut Watermark,
    read: BeatRead,
    (key, due, now): (&str, u64, u64),
    (today, cap): (u64, Cap),
    ask: &mut Option<String>,
) -> Result<Pick, String> {
    if *w != read.before {
        return Ok(None);
    }
    let seen = w.due != 0 && due > w.due;
    w.due = w.due.max(due);
    if !seen || w.paused.is_some() {
        return Ok(None);
    }
    let news = read.news?;
    if let Err(why) = w.check(today, cap, news.as_ref().map(|_| Change::Said)) {
        w.held(today, why);
        return Ok(None);
    }
    let Some((text, newest)) = news else {
        return Ok(None);
    };
    let last = w.last.as_ref().map(|b| b.thread.clone());
    let last = last.filter(|t| !t.is_empty());
    if let Some(t) = &last
        && let Some(by) = w.streak.read(read.unread)
    {
        w.paused = Some(Paused::Stalled { by });
        *ask = Some(t.clone());
        return Ok(None);
    }
    w.ran(today, newest);
    let run = format!("routine-{key}-{due}-{newest}");
    w.last = Some(beat(now, &run, &text));
    Ok(Some((text, run, last)))
}

impl<H: Host> Runner<H> {
    pub(super) fn consolidate(&self, now: u64, offset: i32) {
        for p in agents::list(self.config.as_deref(), &self.data) {
            let c = p.consolidate.clone().unwrap_or_default();
            if !c.on {
                continue;
            }
            let Some(due) = c.schedule().and_then(|s| s.latest(now, offset)) else {
                continue;
            };
            let key = format!("{CONSOLIDATE}-{}", p.id);
            let line = history::watermark(&self.data, &key, |w| {
                let run = (w.due != 0 && due > w.due).then_some(w.line);
                w.due = w.due.max(due);
                run
            });
            if matches!(line, Ok(Some(_)))
                && let Some(home) = self
                    .config
                    .as_deref()
                    .and_then(|d| agents::home(d, &p.id).ok())
                && let Err(e) = crate::memory::prune(&home, now, c.log_days)
            {
                crate::note!("cooee: logs: {e}");
            }
            let news = match line {
                Ok(Some(line)) => self.hub.news(&p.id, (line, false)),
                Ok(None) => continue,
                Err(e) => Err(e.to_string()),
            };
            let ran = news.and_then(|news| {
                let Some(_) = news else { return Ok(()) };
                let mark = (CONSOLIDATE, "Consolidation");
                let text = (CONSOLIDATION, format!("routine-{key}-{due}"));
                self.as_persona(&p, (&c.model, &c.effort), mark, text, None)
                    .map(drop)
            });
            if let Err(e) = ran {
                crate::note!("cooee: routines: {key}: {e}");
            }
        }
    }

    pub(super) fn heartbeat(self: &Arc<Self>, now: u64, offset: i32) {
        for p in agents::list(self.config.as_deref(), &self.data) {
            let Some(h) = p.heartbeat.as_ref().filter(|h| h.on) else {
                continue;
            };
            let Some(due) = h.schedule().and_then(|s| s.latest(now, offset)) else {
                continue;
            };
            let key = format!("{HEARTBEAT}-{}", p.id);
            let (cap, today) = (h.per_day.unwrap_or(Heartbeat::PER_DAY), day(now, offset));
            let Some(read) = self.beat_read(&p.id, &key, due) else {
                continue;
            };
            let mut ask = None;
            let picked = history::watermark(&self.data, &key, |w| {
                pick(w, read, (&key, due, now), (today, cap), &mut ask)
            });
            let ran = picked.map_err(|e| e.to_string()).and_then(|news| {
                if let Some(t) = ask {
                    self.ask_keep_beat(&p, &t);
                }
                let Some((news, run, last)) = news? else {
                    return Ok(());
                };
                let ran = self.run_beat(&p, h, &news, run);
                self.beat_ran(&p, &key, ran.as_ref(), last.as_deref())
            });
            if let Err(e) = ran {
                crate::note!("cooee: routines: {key}: {e}");
            }
        }
    }

    fn beat_read(&self, persona: &str, key: &str, due: u64) -> Option<BeatRead> {
        let before = match history::watermark(&self.data, key, |w| w.clone()) {
            Ok(w) => w,
            Err(e) => {
                crate::note!("cooee: routines: {key}: {e}");
                return None;
            }
        };
        let ready = before.due != 0 && due > before.due && before.paused.is_none();
        let news = if ready {
            self.hub.news(persona, (before.line, true))
        } else {
            Ok(None)
        };
        let unread = ready
            && before
                .last
                .as_ref()
                .is_some_and(|b| !b.thread.is_empty() && self.hub.unseen(&b.thread));
        Some(BeatRead {
            before,
            news,
            unread,
        })
    }

    pub(super) fn as_persona(
        &self,
        p: &agents::Agent,
        (model, effort): (&str, &str),
        (id, name): (&str, &str),
        (text, random): (&str, String),
        policy: Option<&str>,
    ) -> Result<String, String> {
        let (cheap_model, cheap_effort) = self.hub.cheapest(&p.agent);
        let pick = |own: &str, cheap: String| {
            if own.is_empty() {
                cheap
            } else {
                own.to_owned()
            }
        };
        let who = Who {
            agent: p.agent.clone(),
            account: p.account.clone().unwrap_or_default(),
            profile: p.id.clone(),
            folder: PathBuf::new(),
            model: pick(model, cheap_model),
            effort: pick(effort, cheap_effort),
        };
        let routine = Mark {
            id: id.to_owned(),
            name: name.to_owned(),
        };
        let launch = Launch {
            text,
            key: &random,
            routine: &routine,
            policy,
        };
        self.hub.start(&who, launch)
    }
}
