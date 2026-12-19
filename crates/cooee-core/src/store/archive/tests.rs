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
