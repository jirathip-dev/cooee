use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use super::*;
use crate::{
    api::{Happening, Repeat, RoutineDraft, RoutineSave, RoutineSheet, Weekday},
    routines::{RUNS, Trigger, Went},
};

const DAY: u64 = 1440 * MIN;

pub(super) const FILES: Vault = Vault {
    get: crate::secrets::get,
    set: |data, name, value| {
        crate::write_private(&data.join("secrets").join(name), value.as_bytes())
    },
    remove: |data, name| fs::remove_file(data.join("secrets").join(name)),
};

fn plan() -> RoutineDraft {
    RoutineDraft {
        name: "Morning plan".to_owned(),
        prompt: "Read my calendar.".to_owned(),
        time: "7:30".to_owned(),
        ..RoutineDraft::blank("ada".to_owned(), "2024-11-11".to_owned())
    }
}

fn webhook() -> RoutineDraft {
    RoutineDraft {
        event: Some(Happening::Webhook),
        ..plan()
    }
}

fn add(r: &Runner<Fake>, d: RoutineDraft) -> RoutineSheet {
    r.add(d, &chat("t-1"), MON).unwrap()
}

fn saved(r: &Runner<Fake>, id: &str, draft: RoutineDraft) -> Result<RoutineSheet, String> {
    r.save(id, RoutineSave { draft, on: true }, MON)
}

fn key_file(data: &Path, id: &str) -> PathBuf {
    let name = format!("ROUTINE_{}", id.trim_start_matches("r-"));
    data.join("secrets").join(name)
}

#[test]
fn a_new_routine_shows_as_it_was_typed_and_its_chat_gets_the_line() {
    let (r, fake, _) = runner("sheet-new", false);
    let blank = r.blank("ada", MON);
    assert_eq!((blank.next.as_str(), blank.on), ("new routine", true));
    assert_eq!((blank.id.as_str(), blank.draft.time.as_str()), ("", "9:00"));
    assert!(
        blank.offers.is_empty(),
        "nothing reaches a Mac without hooks"
    );
    let made = add(&r, plan());
    assert_eq!(made.next, "next run today at 7:30");
    assert_eq!(
        (made.draft.prompt.as_str(), made.on),
        ("Read my calendar.", true)
    );
    assert_eq!(made.runs, []);
    let (thread, line) = fake.with(|s| s.said.remove(0));
    assert_eq!(thread, "t-1");
    let Body::Routine { when, place, .. } = line else {
        panic!("{line:?}")
    };
    assert_eq!(when, "Every day at 7:30");
    assert_eq!(place, "each run a new thread");
    let again = r.sheet(&made.id, MON).unwrap();
    assert_eq!(again, made);
}

#[test]
fn a_wrong_value_names_its_field_and_nothing_is_saved() {
    let (r, _, _) = runner("sheet-wrong", false);
    let new = |d: RoutineDraft| r.add(d, &chat("t-1"), MON).unwrap_err();
    let time = "7.30".to_owned();
    assert_eq!(
        new(RoutineDraft { time, ..plan() }),
        "BAD_TIME: Write the time like 7:30."
    );
    let gone = RoutineDraft {
        repeat: Repeat::Once,
        date: "2024-11-10".to_owned(),
        ..plan()
    };
    assert_eq!(new(gone), "BAD_DATE: Pick a time later than now.");
    assert!(new(webhook()).starts_with("BAD_EVENT: Nothing outside"));
    assert_eq!(r.list().unwrap(), []);
    let made = add(&r, plan());
    let prompt = String::new();
    let e = saved(&r, &made.id, RoutineDraft { prompt, ..plan() }).unwrap_err();
    assert_eq!(e, "BAD_PROMPT: Say what to do.");
    assert_eq!(r.sheet(&made.id, MON).unwrap(), made);
    assert_eq!(saved(&r, "r-9", plan()).unwrap_err(), "no routine r-9");
}

#[test]
fn an_edit_changes_what_it_runs_on_and_the_switch_pauses_it() {
    let (r, _, _) = runner("sheet-edit", false);
    let id = add(&r, plan()).id;
    let weekly = RoutineDraft {
        repeat: Repeat::Weekly,
        days: vec![Weekday::Fri],
        time: "18:00".to_owned(),
        ..plan()
    };
    let made = saved(&r, &id, weekly.clone()).unwrap();
    assert_eq!(
        made.draft,
        RoutineDraft {
            agent: made.draft.agent.clone(),
            cron: "0 18 * * 5".to_owned(),
            ..weekly.clone()
        }
    );
    let rt = r.list().unwrap().remove(0);
    assert_eq!(r.says(&rt, MON), "Fri at 18:00");
    let off = RoutineSave {
        draft: weekly.clone(),
        on: false,
    };
    assert!(!r.save(&id, off, MON).unwrap().on);
    assert!(saved(&r, &id, weekly).unwrap().on);
}

#[test]
fn a_new_time_keeps_the_end_of_a_repeating_routine() {
    let (r, _, _) = runner("sheet-until", true);
    let id = add(&r, plan()).id;
    let end = MON + 7 * DAY;
    r.change(|b| {
        b.routines[0].ends_at = Some(end);
        Ok(())
    })
    .unwrap();
    let ends = |draft: RoutineDraft| {
        saved(&r, &id, draft).unwrap();
        r.list().unwrap().remove(0).ends_at
    };
    let time = "8:00".to_owned();
    assert_eq!(ends(RoutineDraft { time, ..plan() }), Some(end));
    let rt = r.list().unwrap().remove(0);
    assert_eq!(
        r.says(&rt, MON),
        "Every day at 8:00 · until 2024-11-18 00:00"
    );
    let repeat = Repeat::Weekly;
    assert_eq!(ends(RoutineDraft { repeat, ..plan() }), Some(end));
    assert_eq!(ends(webhook()), Some(end), "an event stops there too");
}

#[test]
fn a_once_routine_made_to_repeat_loses_the_end_of_its_one_run() {
    let (r, _, _) = runner("sheet-once-repeat", false);
    let once = RoutineDraft {
        repeat: Repeat::Once,
        date: "2024-11-12".to_owned(),
        ..plan()
    };
    let id = add(&r, once.clone()).id;
    let ends = || r.list().unwrap().remove(0).ends_at;
    assert_eq!(ends(), Some(MON + DAY + 451 * MIN));
    let date = "2024-11-13".to_owned();
    saved(&r, &id, RoutineDraft { date, ..once }).unwrap();
    assert_eq!(ends(), Some(MON + 2 * DAY + 451 * MIN));
    saved(&r, &id, plan()).unwrap();
    assert_eq!(ends(), None);
}

#[test]
fn the_last_ten_runs_are_kept_after_a_restart_each_with_how_it_went() {
    let (r, fake, d) = runner("sheet-runs", false);
    let id = add(&r, plan()).id;
    let at = |day: u64| MON + day * DAY + 450 * MIN;
    for day in 0..12 {
        r.tick(at(day) + 1000);
        let key = format!("routine-{id}-{}", at(day));
        fake.with(|s| s.went.insert(key, Went::Done));
    }
    fake.with(|s| s.fail = Some("calendar signed out".to_owned()));
    r.tick(at(12) + 1000);
    fake.with(|s| s.went.clear());
    let again = Runner::new(Arc::clone(&fake), (Some(&d), &d), None).pinned(0);
    let runs = again.sheet(&id, at(12) + 2 * MIN).unwrap().runs;
    assert_eq!(runs.len(), RUNS);
    let shown = |i: usize| (runs[i].when.as_str(), runs[i].said.as_str(), runs[i].failed);
    assert_eq!(
        shown(0),
        ("Today 7:30", "Failed: calendar signed out", true)
    );
    assert_eq!(shown(1), ("Yesterday 7:30", "Done", false));
    assert!(runs[1..].iter().all(|p| p.said == "Done" && !p.failed));
}

#[test]
fn a_run_under_way_says_so_until_its_chat_knows_how_it_went() {
    let (r, fake, _) = runner("sheet-running", false);
    let id = add(&r, plan()).id;
    let due = MON + 450 * MIN;
    r.tick(due + MIN);
    let said = || r.sheet(&id, due + 2 * MIN).unwrap().runs[0].said.clone();
    assert_eq!(said(), "Running");
    let why = "no reply.".to_owned();
    let key = format!("routine-{id}-{due}");
    fake.with(|s| s.went.insert(key, Went::Failed { why }));
    assert_eq!(said(), "Failed: no reply");
    r.tick(due + 3 * MIN);
    fake.with(|s| s.went.clear());
    assert_eq!(said(), "Failed: no reply", "the tick saved it");
}

#[test]
fn a_webhook_gets_its_own_key_which_goes_with_it() {
    let (r, _, d) = runner("sheet-webhook", true);
    let made = add(&r, webhook());
    assert!(made.url.unwrap().ends_with(&made.id));
    assert_eq!(made.offers, [Happening::Webhook, Happening::Github]);
    let key = r.key(&made.id).unwrap();
    assert_eq!(key.len(), 64);
    let renamed = RoutineDraft {
        name: "Alarm".to_owned(),
        ..webhook()
    };
    saved(&r, &made.id, renamed).unwrap();
    assert_eq!(r.key(&made.id).unwrap(), key, "an edit keeps the key");
    saved(&r, &made.id, plan()).unwrap();
    assert!(!key_file(&d, &made.id).exists());
    assert!(
        r.key(&made.id)
            .unwrap_err()
            .starts_with("no webhook routine")
    );
    let second = add(&r, webhook()).id;
    assert!(key_file(&d, &second).exists());
    r.delete(&second).unwrap();
    assert!(!key_file(&d, &second).exists());
}

#[test]
fn a_key_the_owner_named_is_not_shown_and_is_kept() {
    let (r, _, d) = runner("sheet-named", true);
    let id = add(&r, webhook()).id;
    crate::write_private(&d.join("secrets/BELL"), b"s3cret").unwrap();
    r.change(|b| {
        let Trigger::Webhook(h) = &mut b.routines[0].trigger else {
            panic!()
        };
        h.secret = "BELL".to_owned();
        Ok(())
    })
    .unwrap();
    let e = r.key(&id).unwrap_err();
    assert!(e.contains("BELL") && !e.contains("s3cret"), "{e}");
    r.delete(&id).unwrap();
    assert!(d.join("secrets/BELL").exists());
}

#[test]
fn a_bots_routines_go_at_once_with_their_keys_and_none_when_that_cannot_be_saved() {
    let (r, fake, d) = runner("sheet-gone", true);
    let theirs = |id: &str, bot: &str| Thread {
        profile: bot.to_owned(),
        ..chat(id)
    };
    fake.with(|s| s.threads.insert("seat".to_owned(), theirs("seat", "ada")));
    let make = |from: &Thread| r.add(webhook(), from, MON).unwrap().id;
    let (own, kept) = (make(&theirs("t-1", "ada")), make(&theirs("t-1", "bo")));
    let seated = make(&theirs("seat", "ada"));
    r.change(|b| {
        let thread = "seat".to_owned();
        b.routines[2].place = Place::Chat { thread };
        Ok(())
    })
    .unwrap();
    let ids = |all: Vec<Routine>| all.into_iter().map(|r| r.id).collect::<Vec<_>>();
    assert_eq!(ids(r.of("ada").unwrap()), [own.clone(), seated.clone()]);

    let was = fs::metadata(&d).unwrap().permissions();
    fs::set_permissions(&d, fs::Permissions::from_mode(0o555)).unwrap();
    let failed = r.delete_of("ada");
    fs::set_permissions(&d, was).unwrap();
    assert!(failed.is_err());
    assert_eq!(r.list().unwrap().len(), 3);
    assert!(key_file(&d, &own).exists() && key_file(&d, &seated).exists());

    r.delete_of("ada").unwrap();
    assert_eq!(ids(r.list().unwrap()), std::slice::from_ref(&kept));
    assert!(!key_file(&d, &own).exists() && !key_file(&d, &seated).exists());
    assert!(key_file(&d, &kept).exists());
}
