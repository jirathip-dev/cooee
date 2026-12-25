mod alerts;
mod beats;
mod events;
mod once;
mod sheet;

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use super::*;
use crate::routines::{Ask, Book, Hooks, Outcome, Paused, Place, Routine, Run, Stall};

pub(super) const MIN: u64 = 60_000;
pub(super) const MON: u64 = 1_731_283_200_000;

#[derive(Default)]
pub(super) struct State {
    pub said: Vec<(String, Body)>,
    pub proposed: Vec<(String, (String, String), Approved)>,
    pub kept: Vec<(String, String, Picked)>,
    pub queued: Vec<(String, String, String, Mark)>,
    pub started: Vec<(Who, String, String, Mark, Option<String>)>,
    pub alerts: Vec<Alert>,
    pub threads: HashMap<String, Thread>,
    pub unseen: Vec<String>,
    pub news: Option<(String, u64)>,
    pub inboxes: HashMap<String, Inbox>,
    pub pages: HashMap<String, String>,
    pub fail: Option<String>,
    pub went: HashMap<String, Went>,
}

#[derive(Default)]
pub(super) struct Fake(pub Mutex<State>);

impl Fake {
    pub fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.0.lock().unwrap())
    }
}

impl Host for Fake {
    fn token_of(&self, thread: &str, token: &str) -> Result<Thread, String> {
        let t = self.thread(thread)?;
        (token == "tok").then_some(t).ok_or("BAD_TOKEN".to_owned())
    }
    fn inbox(&self, persona: &str) -> Option<Inbox> {
        self.with(|s| s.inboxes.get(persona).cloned())
    }
    fn say(&self, thread: &str, body: Body) -> Result<(), String> {
        self.with(|s| s.said.push((thread.to_owned(), body)));
        Ok(())
    }
    fn propose_later(&self, t: &str, what: (String, String), then: Approved) -> Result<(), String> {
        self.with(|s| s.proposed.push((t.to_owned(), what, then)));
        Ok(())
    }
    fn ask_keep(&self, thread: &str, what: String, then: Picked) -> Result<(), String> {
        self.with(|s| s.kept.push((thread.to_owned(), what, then)));
        Ok(())
    }
    fn thread(&self, id: &str) -> Result<Thread, String> {
        self.with(|s| s.threads.get(id).cloned())
            .ok_or_else(|| format!("no thread {id}"))
    }
    fn unseen(&self, id: &str) -> bool {
        self.with(|s| s.unseen.iter().any(|u| u == id))
    }
    fn went(&self, _: &str, key: &str) -> Went {
        self.with(|s| s.went.get(key).cloned())
            .unwrap_or(Went::Running)
    }
    fn news(&self, _: &str, _: (u64, bool)) -> Result<Option<(String, u64)>, String> {
        Ok(self.with(|s| s.news.clone()))
    }
    fn queue_as(&self, thread: &str, (text, key): (&str, &str), r: &Mark) -> Result<(), String> {
        self.with(|s| {
            if let Some(why) = &s.fail {
                return Err(why.clone());
            }
            s.queued.push((
                thread.to_owned(),
                text.to_owned(),
                key.to_owned(),
                r.clone(),
            ));
            Ok(())
        })
    }
    fn start(&self, who: &Who, l: Launch<'_>) -> Result<String, String> {
        self.with(|s| {
            if let Some(why) = &s.fail {
                return Err(why.clone());
            }
            let id = format!("t-new-{}", s.started.len());
            let policy = l.policy.map(ToOwned::to_owned);
            let run = (who.clone(), l.text.to_owned(), l.key.to_owned());
            s.started
                .push((run.0, run.1, run.2, l.routine.clone(), policy));
            Ok(id)
        })
    }
    fn cheapest(&self, _: &str) -> (String, String) {
        ("cheap".to_owned(), "low".to_owned())
    }
    fn alert(&self, a: &Alert) {
        self.with(|s| s.alerts.push(a.clone()));
    }
    fn get(&self, url: &str, _: &[String]) -> Result<(u16, String), String> {
        let page = self.with(|s| s.pages.get(url).cloned());
        Ok(page.map_or((404, String::new()), |p| (200, p)))
    }
}

pub(super) fn dir(name: &str) -> PathBuf {
    let d = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-runner-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&d).ok();
    fs::create_dir_all(&d).unwrap();
    d
}

pub(super) fn chat(id: &str) -> Thread {
    Thread {
        id: id.to_owned(),
        agent: "fake-acp".to_owned(),
        model: "m".to_owned(),
        ..Thread::default()
    }
}

pub(super) fn runner(name: &str, hooks: bool) -> (Arc<Runner<Fake>>, Arc<Fake>, PathBuf) {
    let d = dir(name);
    let fake = Arc::new(Fake::default());
    fake.with(|s| s.threads.insert("t-1".to_owned(), chat("t-1")));
    let hooks = hooks.then(|| Hooks {
        bind: "127.0.0.1:1".parse().unwrap(),
        url: "https://mac.example/hooks/github".to_owned(),
        api: "https://api.example".to_owned(),
    });
    let r = Arc::new(
        Runner::new(Arc::clone(&fake), (Some(&d), &d), hooks)
            .pinned(0)
            .keeping(sheet::FILES),
    );
    (r, fake, d)
}

pub(super) fn ask(json: serde_json::Value) -> Ask {
    serde_json::from_value(json).unwrap()
}

fn book(r: &Runner<Fake>) -> Book {
    r.file.load().unwrap()
}

#[test]
fn a_schedule_is_made_at_once_and_its_chat_gets_the_line_but_a_run_cannot_make_one() {
    let (r, fake, _) = runner("make", false);
    let a = ask(serde_json::json!({ "name": "Daily", "when": "0 9 * * *", "prompt": "go" }));
    let said = r.create(("t-1", "tok"), a.clone(), MON).unwrap();
    assert!(said.starts_with("Made routine r-"), "{said}");
    let (thread, body) = fake.with(|s| s.said.remove(0));
    assert_eq!(thread, "t-1");
    let Body::Routine { when, place, .. } = body else {
        panic!("{body:?}")
    };
    assert_eq!(
        (when.as_str(), place.as_str()),
        ("every day 09:00", "in this chat")
    );
    assert_eq!(
        r.create(("t-1", "bad"), a.clone(), MON).unwrap_err(),
        "BAD_TOKEN"
    );
    let mark = Mark {
        id: "r-1".to_owned(),
        name: "x".to_owned(),
    };
    fake.with(|s| s.threads.get_mut("t-1").unwrap().routine = Some(mark));
    assert!(
        r.create(("t-1", "tok"), a, MON)
            .unwrap_err()
            .starts_with("NOT_HERE")
    );
    assert_eq!(r.list().unwrap().len(), 1);
}

#[test]
fn a_script_or_an_outside_trigger_is_only_proposed_and_saved_on_approval() {
    let (r, fake, _) = runner("propose", false);
    let github = ask(
        serde_json::json!({ "name": "PRs", "github": { "repo": "o/app", "events": ["push"] }, "prompt": "look" }),
    );
    assert!(
        r.create(("t-1", "tok"), github, MON)
            .unwrap_err()
            .starts_with("NO_HOOKS")
    );
    let script = ask(
        serde_json::json!({ "name": "Disk", "when": "0 9 * * *", "script": { "run": "df -h", "mode": "post" } }),
    );
    let said = r.create(("t-1", "tok"), script, MON).unwrap();
    assert!(said.starts_with("Proposed."), "{said}");
    assert!(r.list().unwrap().is_empty(), "nothing saved yet");
    let (thread, (tool, shown), then) = fake.with(|s| s.proposed.remove(0));
    assert_eq!(thread, "t-1");
    assert_eq!(
        (tool.as_str(), shown.as_str()),
        (
            "save routine Disk: every day 09:00, in this chat, a script that posts its output",
            "df -h"
        )
    );
    assert_eq!(then().unwrap(), "saved routine Disk");
    assert_eq!(r.list().unwrap().len(), 1);
}

#[test]
fn a_due_time_runs_once_in_its_chat_and_stop_routine_ends_it() {
    let (r, fake, _) = runner("tick", false);
    let a =
        ask(serde_json::json!({ "name": "Daily", "when": "0 9 * * *", "prompt": "due {{due}}" }));
    r.create(("t-1", "tok"), a, MON - 1440 * MIN).unwrap();
    let nine = MON + 9 * 60 * MIN;
    r.tick(nine + MIN);
    r.tick(nine + 2 * MIN);
    let queued = fake.with(|s| s.queued.clone());
    assert_eq!(queued.len(), 1, "once per due time");
    let (thread, text, key, mark) = &queued[0];
    assert_eq!(
        (thread.as_str(), text.as_str()),
        ("t-1", "due 2024-11-11 09:00")
    );
    let id = r.list().unwrap()[0].id.clone();
    assert_eq!(
        (key.clone(), mark.id.clone()),
        (format!("routine-{id}-{nine}"), id.clone())
    );
    let last = r.list().unwrap()[0].last_run.clone().unwrap();
    assert_eq!(
        last.outcome,
        Outcome::Ran {
            thread: "t-1".to_owned(),
            broke: None
        }
    );
    let e = r.stop(("t-1", "tok"), "r-nope", nine).unwrap_err();
    assert!(e.starts_with("NO_ROUTINE"), "{e}");
    assert!(
        r.stop(("t-1", "tok"), &id, nine)
            .unwrap()
            .starts_with("Ended routine Daily.")
    );
    r.tick(nine + 1440 * MIN);
    assert_eq!(
        fake.with(|s| s.queued.len()),
        1,
        "an ended routine doesn't run"
    );
    assert_eq!(
        r.when(&r.list().unwrap()[0], nine),
        "every day 09:00 · ended 2024-11-11 09:00 by stop_routine"
    );
}

#[test]
fn three_failed_runs_pause_it_with_a_note_and_a_closed_chat_pauses_it_at_once() {
    let (r, fake, _) = runner("stall", false);
    let a = ask(serde_json::json!({ "name": "Daily", "when": "0 9 * * *", "prompt": "go" }));
    r.create(("t-1", "tok"), a, MON - 1440 * MIN).unwrap();
    fake.with(|s| s.fail = Some("busy".to_owned()));
    for day in 0..3 {
        r.tick(MON + day * 1440 * MIN + 9 * 60 * MIN + MIN);
    }
    let paused = r.list().unwrap()[0].paused.clone();
    assert_eq!(paused, Some(Paused::Stalled { by: Stall::Failing }));
    let note = fake.with(|s| s.said.last().cloned()).unwrap();
    let Body::Note { text } = note.1 else {
        panic!()
    };
    assert!(
        text.starts_with("Paused routine Daily: its last 3 runs failed (busy)."),
        "{text}"
    );
    assert_eq!(
        r.keep(&r.list().unwrap()[0].id, true, MON).unwrap(),
        "kept running"
    );
    assert_eq!(r.list().unwrap()[0].paused, None);
    fake.with(|s| s.threads.get_mut("t-1").unwrap().closed = true);
    r.tick(MON + 5 * 1440 * MIN + 9 * 60 * MIN + MIN);
    let rt = r.list().unwrap()[0].clone();
    assert_eq!(
        rt.paused,
        Some(Paused::ChatGone {
            thread: "t-1".to_owned()
        })
    );
    assert_eq!(
        fake.with(|s| s.alerts.last().unwrap().title.clone()),
        "Routine Daily paused"
    );
}

#[test]
fn five_unread_results_ask_to_keep_it_and_stop_ends_it() {
    let (r, fake, _) = runner("unread", false);
    let a = ask(serde_json::json!({ "name": "Daily", "when": "0 9 * * *", "prompt": "go" }));
    r.create(("t-1", "tok"), a, MON - 1440 * MIN).unwrap();
    fake.with(|s| s.unseen.push("t-1".to_owned()));
    fake.with(|s| s.news = Some(("new".to_owned(), 1)));
    for day in 0..7 {
        r.tick(MON + day * 1440 * MIN + 9 * 60 * MIN + MIN);
    }
    let rt: Routine = r.list().unwrap()[0].clone();
    assert_eq!(rt.paused, Some(Paused::Stalled { by: Stall::Unread }));
    assert_eq!(
        fake.with(|s| s.queued.len()),
        5,
        "the sixth due time asks instead"
    );
    let (thread, what, then) = fake.with(|s| s.kept.remove(0));
    assert_eq!(thread, "t-1");
    assert_eq!(
        what,
        "Routine Daily: its last 5 results went unread. Keep running?"
    );
    assert_eq!(then("stop").unwrap(), "stopped");
    assert!(matches!(
        r.list().unwrap()[0].paused,
        Some(Paused::Ended(_))
    ));
    let r2: &Book = &book(&r);
    assert!(matches!(r2.routines[0].place, Place::Chat { .. }));
    assert!(matches!(r2.routines[0].last_run, Some(Run { .. })));
}

#[test]
fn an_offset_reads_as_minutes() {
    assert_eq!(super::minutes("+0700"), Some(420));
    assert_eq!(super::minutes("-0330"), Some(-210));
    assert_eq!(super::minutes("0700"), None);
}
