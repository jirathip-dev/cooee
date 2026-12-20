use std::fs;

use super::super::{
    Page, Thread,
    files::tests::{item, sample, scratch},
    items::tests::ids,
};
use super::*;

fn at(mut item: Item, at: u64) -> Item {
    item.at = at;
    item
}

fn keys(toml: &str) -> crate::config::History {
    toml::from_str::<crate::Config>(toml).unwrap().history
}

fn hot_rows(store: &Store, id: &str) -> i64 {
    store
        .db()
        .query_row("SELECT COUNT(*) FROM items WHERE thread = ?1", [id], |r| {
            r.get(0)
        })
        .unwrap()
}

fn seed_ended(store: &Store, id: &str, closed: bool, last: u64) -> Vec<Item> {
    store
        .save(&Thread {
            closed,
            ..sample(id, id)
        })
        .unwrap();
    let items = vec![
        at(item(1, "you", &format!("archived question {id}")), last - 2),
        at(item(2, "tool", "ls"), last - 1),
        at(item(3, "agent", "the archived answer"), last),
    ];
    for i in &items {
        store.append(id, i).unwrap();
    }
    items
}

#[test]
fn a_thread_past_hot_days_is_archived_and_reopens_with_every_item() {
    let dir = scratch("retain-move");
    let store = Store::open(&dir).unwrap();
    let old = seed_ended(&store, "old", true, 40 * DAY);
    let open = seed_ended(&store, "open", false, 40 * DAY);
    let recent = seed_ended(&store, "recent", true, 60 * DAY);
    let now = 75 * DAY;
    assert_eq!(store.retain(now, &keys("")).unwrap().items, 5);
    assert_eq!(store.retain(now, &keys("")).unwrap().items, 0);
    let zst = fs::read(dir.join("archive/threads-1970-02.jsonl.zst")).unwrap();
    assert_eq!(zst.get(..4), Some(&[0x28, 0xb5, 0x2f, 0xfd][..]));
    assert_eq!(
        (
            hot_rows(&store, "old"),
            hot_rows(&store, "open"),
            hot_rows(&store, "recent")
        ),
        (0, 1, 3)
    );
    drop(store);
    let store = Store::open(&dir).unwrap();
    assert_eq!(store.items("old").unwrap(), old);
    assert_eq!(store.items("open").unwrap(), open);
    assert_eq!(ids(&store.page("open", Page::Last, 1).unwrap()), [3]);
    assert_eq!(
        ids(&store.page("open", Page::Before(3), 5).unwrap()),
        [1, 2]
    );
    assert_eq!(store.whole("open").unwrap(), open);
    assert_eq!(store.items("recent").unwrap(), recent);
    assert_eq!(ids(&store.page("old", Page::Last, 2).unwrap()), [2, 3]);
    assert_eq!(ids(&store.page("old", Page::Before(3), 1).unwrap()), [2]);
    assert_eq!(ids(&store.page("old", Page::After(1), 5).unwrap()), [2, 3]);
    let read = history::read(&store, "old", None).unwrap();
    assert!(read.contains("owner: archived question old"), "{read}");
    let found = history::search(&store, &["old".to_owned()], "archived question", 5).unwrap();
    assert!(found.starts_with("old 1970-02-"), "{found}");
    let more = at(item(4, "you", "back again"), now);
    store.append("old", &more).unwrap();
    let mut all = old;
    all.push(more);
    assert_eq!(store.items("old").unwrap(), all);
}

#[test]
fn a_trimmed_tool_item_shows_its_head_and_tail_and_its_whole_text_comes_back() {
    let dir = scratch("retain-trim");
    let store = Store::open(&dir).unwrap();
    let long = format!("HEAD{}TAIL", "ก".repeat(5000));
    let tool = at(item(1, "tool", &long), DAY);
    let short = at(item(2, "tool", "ls"), DAY);
    let said = at(item(3, "agent", &long), DAY);
    for i in [&tool, &short, &said] {
        store.append("t", i).unwrap();
    }
    assert_eq!(store.retain(9 * DAY, &keys("")).unwrap().items, 1);
    assert_eq!(store.retain(9 * DAY, &keys("")).unwrap().items, 0);
    let items = store.items("t").unwrap();
    let Some(Item {
        body: crate::Body::Tool { subject: title, .. },
        ..
    }) = items.first()
    else {
        panic!("{items:?}");
    };
    assert!(
        title.starts_with("HEADก") && title.ends_with("กTAIL"),
        "{title}"
    );
    assert!(
        title.contains("trimmed") && title.len() < 4096,
        "{}",
        title.len()
    );
    assert_eq!(items.get(1..), Some(&[short.clone(), said.clone()][..]));
    assert_eq!(store.whole("t").unwrap(), [tool, short, said]);
    assert!(dir.join("archive/threads-1970-01.jsonl.zst").is_file());
}

#[test]
fn changing_a_key_changes_the_behaviour() {
    let dir = scratch("retain-keys");
    let store = Store::open(&dir).unwrap();
    seed_ended(&store, "a", true, 40 * DAY);
    let long = at(item(1, "tool", &"x".repeat(3000)), 40 * DAY);
    store.append("b", &long).unwrap();
    let now = 75 * DAY;
    let keep = "[history]\nhot_days = 40\ntrim_after_days = 40\ntrim_over_kb = 3\n";
    assert_eq!(store.retain(now, &keys(keep)).unwrap().items, 0);
    assert_eq!(
        store
            .retain(now, &keys("[history]\nhot_days = 30"))
            .unwrap()
            .items,
        3
    );
    assert_eq!(
        store
            .retain(now, &keys("[history]\ntrim_over_kb = 2"))
            .unwrap()
            .items,
        1
    );
    assert_eq!(hot_rows(&store, "a"), 0);
    assert_eq!(store.whole("b").unwrap(), [long]);
    for bad in ["hot_dayz = 1", "archive_max_dayz = 1", "files_max_mb = -1"] {
        assert!(toml::from_str::<crate::Config>(&format!("[history]\n{bad}")).is_err());
    }
}

#[test]
fn a_retried_month_write_adds_no_duplicate_lines() {
    let dir = scratch("retain-retry");
    let store = Store::open(&dir).unwrap();
    let lines = [Line {
        thread: "old".to_owned(),
        whole: false,
        item: item(1, "you", "hello"),
    }];
    store.write_month("1970-01", &lines).unwrap();
    store.write_month("1970-01", &lines).unwrap();
    let held = read_month(&store.month_path("1970-01")).unwrap();
    assert_eq!(held.len(), 1);
}

#[test]
fn a_retain_writes_its_month_files_without_blocking_reads_or_writes() {
    let dir = scratch("retain-unlocked");
    let store = Store::open(&dir).unwrap();
    seed_ended(&store, "old", true, 40 * DAY);
    let kept = seed_ended(&store, "open", false, 40 * DAY);
    let ran = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = std::rc::Rc::clone(&ran);
    MID.with_borrow_mut(|m| {
        *m = Some(Box::new(move |store: &Store| {
            // Both would wait on the db lock or the write transaction if retain still held them.
            assert_eq!(store.items("old").unwrap().len(), 3);
            let changed = at(item(1, "you", "edited while archiving"), 40 * DAY - 2);
            store.append("open", &changed).unwrap();
            seen.set(true);
        }));
    });
    let moved = store.retain(75 * DAY, &keys(""));
    MID.with_borrow_mut(|m| *m = None);
    assert!(ran.get());
    // Item 1 of "open" changed after it was read, so it stays hot; item 2 is archived.
    assert_eq!(moved.unwrap().items, 4);
    assert_eq!(hot_rows(&store, "old"), 0);
    let items = store.items("open").unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items.get(1..), kept.get(1..));
    assert_eq!(
        items.first().map(|i| &i.body),
        Some(&item(1, "you", "edited while archiving").body)
    );
}

#[test]
fn a_remove_waits_for_a_running_retain() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    };
    let dir = scratch("retain-remove");
    let store = Store::open(&dir).unwrap();
    seed_ended(&store, "gone", true, 40 * DAY);
    store.retain(75 * DAY, &keys("")).unwrap();
    let old = seed_ended(&store, "old", true, 40 * DAY);
    let (mid, reached) = mpsc::channel();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let removed = Arc::new(AtomicBool::new(false));
    let (early, done_flag) = (Arc::clone(&removed), Arc::clone(&removed));
    MID.with_borrow_mut(|m| {
        *m = Some(Box::new(move |_: &Store| {
            mid.send(()).unwrap();
            entered_rx.recv().unwrap();
            // Both rewrite month files: a remove in this window could drop the lines just written.
            let waited = done_rx.recv_timeout(std::time::Duration::from_millis(150));
            assert_eq!(waited, Err(mpsc::RecvTimeoutError::Timeout));
            assert!(!early.load(Ordering::SeqCst), "remove ran during retain");
        }));
    });
    std::thread::scope(|s| {
        let store = &store;
        s.spawn(move || {
            reached.recv().unwrap();
            entered_tx.send(()).unwrap();
            store.remove("gone").unwrap();
            done_flag.store(true, Ordering::SeqCst);
            done_tx.send(()).ok();
        });
        let done = store.retain(75 * DAY, &keys(""));
        MID.with_borrow_mut(|m| *m = None);
        done.unwrap();
    });
    assert!(removed.load(Ordering::SeqCst));
    assert_eq!(store.items("old").unwrap(), old);
    assert_eq!(store.items("gone").unwrap(), []);
}

#[test]
fn store_files_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("retain-private");
    let store = Store::open(&dir).unwrap();
    seed_ended(&store, "old", true, 40 * DAY);
    store.retain(75 * DAY, &keys("")).unwrap();
    for file in [
        "cooee.db",
        "threads/old.json",
        "archive/threads-1970-02.jsonl.zst",
    ] {
        let mode = fs::metadata(dir.join(file)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{file}");
    }
}

#[test]
fn a_tool_item_over_the_limit_in_bytes_but_not_in_characters_is_trimmed() {
    let dir = scratch("retain-bytes");
    let store = Store::open(&dir).unwrap();
    let wide = at(item(1, "tool", &"ก".repeat(2000)), DAY);
    store.append("t", &wide).unwrap();
    assert_eq!(store.retain(9 * DAY, &keys("")).unwrap().items, 1);
    assert_eq!(store.whole("t").unwrap(), [wide]);
}

#[test]
fn listing_an_archived_thread_reads_its_month_files_once_and_its_tail_none() {
    let dir = scratch("retain-glance");
    let store = Store::open(&dir).unwrap();
    let old = seed_ended(&store, "old", true, 40 * DAY);
    store.retain(75 * DAY, &keys("")).unwrap();
    month::READS.set(0);
    assert!(store.tail("old", 2).is_none());
    assert_eq!(month::READS.get(), 0);
    let (items, unseen) = store.glance("old", 1).unwrap();
    assert_eq!((items, unseen), (old, 2));
    assert_eq!(month::READS.get(), 1);
}
