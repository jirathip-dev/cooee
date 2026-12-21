use std::{fs, path::Path};

use super::{MIN, MON, runner};
use crate::{
    Body, Chat, Item, Thread, Turn,
    agents::{BEAT, CONSOLIDATION},
    history,
    routines::{Paused, Stall, heartbeat},
};

const HOUR: u64 = 60 * MIN;

fn persona(config: &Path, toml: &str) {
    let d = config.join("agents/ada");
    fs::create_dir_all(&d).unwrap();
    let head = "name = \"Ada\"\nagent = \"fake-acp\"\n";
    fs::write(d.join("agent.toml"), format!("{head}{toml}")).unwrap();
    fs::write(d.join("notify.md"), "anything urgent\n").unwrap();
}

fn reply(text: &str) -> Chat {
    let agent = Item {
        id: 3,
        at: 0,
        seq: 0,
        speaker: String::new(),
        reactions: Vec::new(),
        body: Body::Agent {
            text: text.to_owned(),
            stop_reason: String::new(),
        },
    };
    let mut chat = Chat::default();
    chat.items = vec![agent];
    chat
}

#[test]
fn a_heartbeat_reads_what_is_new_as_the_persona_and_pushes_once_on_notify() {
    let (r, fake, d) = runner("beat", false);
    persona(&d, "[heartbeat]\non = true\n");
    fake.with(|s| s.news = Some(("t-1 owner: hi".to_owned(), 5)));
    r.tick(MON + MIN);
    assert!(
        fake.with(|s| s.started.is_empty()),
        "the first due time only marks"
    );
    r.tick(MON + HOUR + MIN);
    let (who, text, key, mark, policy) = fake.with(|s| s.started.remove(0));
    assert_eq!(
        (
            who.profile.as_str(),
            who.model.as_str(),
            who.effort.as_str()
        ),
        ("ada", "cheap", "low")
    );
    assert!(text.starts_with(BEAT), "{text}");
    assert!(
        text.contains(
            "The owner's notify rule: anything urgent\n\nNew since the last run:\nt-1 owner: hi"
        ),
        "{text}"
    );
    let due = MON + HOUR;
    assert_eq!(key, format!("routine-heartbeat-ada-{due}-5"));
    assert_eq!(
        (mark.id.as_str(), policy.as_deref()),
        ("heartbeat", Some("ask"))
    );
    let meta = Thread {
        id: "t-new-0".to_owned(),
        profile: "ada".to_owned(),
        random_id: key,
        ..Thread::default()
    };
    let done = Turn {
        state: "done".to_owned(),
        ..Turn::default()
    };
    let chat = reply("Your flight moved.\nNOTIFY");
    let alert = heartbeat::ended((Some(&d), &d), &meta, &chat, &done).unwrap();
    assert_eq!(
        (alert.title.as_str(), alert.body.as_str()),
        ("Ada · heartbeat", "Your flight moved.")
    );
    assert_eq!((alert.url.as_str(), alert.item), ("/t/t-new-0", 3));
    assert_eq!(
        heartbeat::ended((Some(&d), &d), &meta, &chat, &done),
        None,
        "once per run"
    );
    let row = r.beat("ada", MON + HOUR + MIN).unwrap();
    assert_eq!(
        row.next.as_deref().unwrap(),
        "last run 2024-11-11 01:01: read 1 new lines, 13 characters · pushed"
    );
    assert_eq!((row.when.as_str(), row.on), ("0 * * * *", true));
}

#[test]
fn a_heartbeat_with_nothing_new_stays_quiet_and_five_unread_runs_ask_to_keep_it() {
    let (r, fake, d) = runner("beat-unread", false);
    persona(
        &d,
        "[consolidate]\non = false\n[heartbeat]\non = true\nper_day = 144\n",
    );
    r.tick(MON + MIN);
    r.tick(MON + HOUR + MIN);
    assert!(fake.with(|s| s.started.is_empty()), "no news, no run");
    fake.with(|s| s.news = Some(("new".to_owned(), 5)));
    fake.with(|s| s.unseen.push("t-new-0".to_owned()));
    for h in 2..9 {
        r.tick(MON + h * HOUR + MIN);
        fake.with(|s| {
            let n = s.started.len();
            s.unseen.push(format!("t-new-{n}"));
        });
    }
    assert_eq!(fake.with(|s| s.started.len()), 5);
    let paused = history::watermark(&d, "heartbeat-ada", |w| w.paused.clone()).unwrap();
    assert_eq!(paused, Some(Paused::Stalled { by: Stall::Unread }));
    assert_eq!(r.paused_beats().len(), 1);
    let (_, what, then) = fake.with(|s| s.kept.remove(0));
    assert_eq!(
        what,
        "Ada's heartbeat: its last 5 results went unread. Keep running?"
    );
    assert_eq!(then("keep").unwrap(), "kept running");
    assert_eq!(r.paused_beats(), []);
}

#[test]
fn a_consolidation_runs_nightly_only_on_news_on_the_cheapest_model() {
    let (r, fake, d) = runner("consolidate", false);
    persona(&d, "[consolidate]\non = true\nmodel = \"big\"\n");
    let three = MON + 3 * HOUR;
    r.tick(three + MIN);
    r.tick(three + 24 * HOUR + MIN);
    assert!(fake.with(|s| s.started.is_empty()), "no news, no run");
    fake.with(|s| s.news = Some(("new".to_owned(), 5)));
    r.tick(three + 48 * HOUR + MIN);
    let (who, text, key, mark, policy) = fake.with(|s| s.started.remove(0));
    assert_eq!((who.model.as_str(), who.effort.as_str()), ("big", "low"));
    assert_eq!(text, CONSOLIDATION);
    assert_eq!(
        key,
        format!("routine-consolidate-ada-{}", three + 48 * HOUR)
    );
    assert_eq!((mark.name.as_str(), policy), ("Consolidation", None));
}

#[test]
fn a_runner_ticking_on_its_beat_is_freed_when_dropped_and_its_beats_stop() {
    let (r, _, _) = runner("freed", true);
    super::super::Runner::every(&r, std::time::Duration::from_hours(1));
    let weak = std::sync::Arc::downgrade(&r);
    drop(r);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while weak.upgrade().is_some() {
            std::thread::yield_now();
        }
        tx.send(()).ok();
    });
    assert!(
        rx.recv_timeout(std::time::Duration::from_secs(10)).is_ok(),
        "its tick and catch-up threads let go of the runner between steps"
    );
}
