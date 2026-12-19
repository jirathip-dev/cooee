use super::super::{
    Page, Thread,
    files::tests::{item, sample, scratch},
    items::tests::ids,
};
use super::*;
use crate::{Item, history};

fn at(mut item: Item, at: u64) -> Item {
    item.at = at;
    item
}

fn keys(toml: &str) -> History {
    toml::from_str::<crate::Config>(toml).unwrap().history
}

fn pragma(store: &Store, name: &str) -> i64 {
    store
        .db()
        .pragma_query_value(None, name, |r| r.get(0))
        .unwrap()
}

fn closed(store: &Store, id: &str, last: u64, n: u64, text: &str) {
    store
        .save(&Thread {
            closed: true,
            ..sample(id, id)
        })
        .unwrap();
    for i in 1..=n {
        let said = at(item(i, "agent", &format!("{id} {i} {text}")), last - n + i);
        store.append(id, &said).unwrap();
    }
}

#[test]
fn a_full_vacuum_db_moves_to_incremental_once_and_keeps_every_item() {
    let dir = scratch("prune-migrate");
    let store = Store::open(&dir).unwrap();
    closed(&store, "a", DAY, 3, "kept");
    let before = store.items("a").unwrap();
    store
        .db()
        .execute_batch("PRAGMA auto_vacuum = NONE; VACUUM;")
        .unwrap();
    assert_eq!(pragma(&store, "auto_vacuum"), 0);
    drop(store);
    let store = Store::open(&dir).unwrap();
    assert_eq!(pragma(&store, "auto_vacuum"), 2);
    assert_eq!(store.items("a").unwrap(), before);
    drop(store);
    let store = Store::open(&dir).unwrap();
    assert_eq!(pragma(&store, "auto_vacuum"), 2);
    assert_eq!(store.items("a").unwrap(), before);
}

fn found(store: &Store, word: &str) -> Vec<(String, u64)> {
    let mut got = Vec::new();
    store
        .said(&[word.to_owned()], |t, i| {
            got.push((t.to_owned(), i.id));
            true
        })
        .unwrap();
    got
}

#[test]
fn the_move_to_incremental_rebuilds_search_against_the_new_rowids() {
    let dir = scratch("prune-reindex");
    let store = Store::open(&dir).unwrap();
    closed(&store, "a", DAY, 2, "apple");
    closed(&store, "b", DAY, 2, "banana");
    // Stand in for a VACUUM that renumbered `items`: every search row now points one item off.
    store
        .db()
        .execute_batch(
            "PRAGMA auto_vacuum = NONE; VACUUM;
             CREATE TEMP TABLE s AS SELECT rowid AS r, text FROM said;
             DELETE FROM said;
             INSERT INTO said (rowid, text) SELECT r + 1, text FROM s;",
        )
        .unwrap();
    assert_ne!(found(&store, "apple"), [("a".into(), 2), ("a".into(), 1)]);
    drop(store);
    let store = Store::open(&dir).unwrap();
    assert_eq!(found(&store, "apple"), [("a".into(), 2), ("a".into(), 1)]);
    assert_eq!(found(&store, "banana"), [("b".into(), 2), ("b".into(), 1)]);
}

#[test]
fn a_stop_between_the_vacuum_and_the_reindex_is_finished_on_the_next_open() {
    let dir = scratch("prune-reindex-stop");
    let store = Store::open(&dir).unwrap();
    closed(&store, "a", DAY, 2, "apple");
    closed(&store, "b", DAY, 2, "banana");
    // The state a stop right after the one-time VACUUM leaves: incremental already, the mark set, search rows off by one.
    store
        .db()
        .execute_batch(
            "PRAGMA user_version = 1;
             CREATE TEMP TABLE s AS SELECT rowid AS r, text FROM said;
             DELETE FROM said;
             INSERT INTO said (rowid, text) SELECT r + 1, text FROM s;",
        )
        .unwrap();
    assert_eq!(pragma(&store, "auto_vacuum"), 2);
    drop(store);
    let store = Store::open(&dir).unwrap();
    assert_eq!(found(&store, "apple"), [("a".into(), 2), ("a".into(), 1)]);
    assert_eq!(found(&store, "banana"), [("b".into(), 2), ("b".into(), 1)]);
    assert_eq!(pragma(&store, "user_version"), 0);
}

#[test]
fn retain_gives_the_archived_pages_back_without_a_full_vacuum() {
    let dir = scratch("prune-vacuum");
    let store = Store::open(&dir).unwrap();
    closed(&store, "big", 40 * DAY, 200, &"x".repeat(8000));
    closed(&store, "small", 70 * DAY, 2, "stays");
    let full = pragma(&store, "page_count");
    let got = store.retain(75 * DAY, &keys("")).unwrap();
    assert_eq!(got.items, 200);
    assert!(pragma(&store, "page_count") * 2 < full, "{full}");
    assert_eq!(pragma(&store, "freelist_count"), 0);
    assert_eq!(store.items("big").unwrap().len(), 200);
    assert_eq!(store.items("small").unwrap().len(), 2);
}

#[test]
fn an_open_threads_old_items_roll_over_and_its_tail_stays_hot() {
    let dir = scratch("prune-rollover");
    let store = Store::open(&dir).unwrap();
    store.save(&sample("bot", "bot")).unwrap();
    let all: Vec<Item> = [10, 11, 40, 70, 74]
        .iter()
        .zip(1..)
        .map(|(day, id)| at(item(id, "you", &format!("turn {id}")), day * DAY))
        .collect();
    for i in &all {
        store.append("bot", i).unwrap();
    }
    let now = 75 * DAY;
    assert_eq!(store.retain(now, &keys("")).unwrap().items, 3);
    assert_eq!(store.retain(now, &keys("")).unwrap().items, 0);
    let hot: i64 = store
        .db()
        .query_row("SELECT count(*) FROM items", [], |r| r.get(0))
        .unwrap();
    assert_eq!(hot, 2);
    assert!(dir.join("archive/threads-1970-01.jsonl.zst").is_file());
    assert!(dir.join("archive/threads-1970-02.jsonl.zst").is_file());
    assert_eq!(store.items("bot").unwrap(), all);
    assert_eq!(store.whole("bot").unwrap(), all);
    assert_eq!(ids(&store.page("bot", Page::Last, 2).unwrap()), [4, 5]);
    assert_eq!(ids(&store.page("bot", Page::Before(4), 2).unwrap()), [2, 3]);
    assert_eq!(ids(&store.page("bot", Page::Before(2), 2).unwrap()), [1]);
    let read = history::read(&store, "bot", None).unwrap();
    assert!(read.contains("turn 1") && read.contains("turn 5"), "{read}");
    let next = at(item(6, "you", "turn 6"), now);
    store.append("bot", &next).unwrap();
    assert_eq!(ids(&store.items("bot").unwrap()), [1, 2, 3, 4, 5, 6]);
}

#[test]
fn the_oldest_archive_months_go_first_by_age_then_by_size() {
    let dir = scratch("prune-archive");
    let store = Store::open(&dir).unwrap();
    for (id, day) in [("a", 40), ("b", 100), ("c", 160)] {
        closed(&store, id, day * DAY, 2, "old");
    }
    let now = 200 * DAY;
    assert_eq!(store.retain(now, &keys("")).unwrap().archives, 0);
    assert_eq!(store.storage().unwrap().archives, 3);
    let by_age = keys("[history]\narchive_max_days = 70");
    assert_eq!(store.retain(now, &by_age).unwrap().archives, 2);
    assert_eq!(store.retain(now, &by_age).unwrap().archives, 0);
    assert!(!dir.join("archive/threads-1970-02.jsonl.zst").exists());
    assert!(!dir.join("archive/threads-1970-04.jsonl.zst").exists());
    assert_eq!(store.items("a").unwrap().len(), 0);
    assert_eq!(store.items("b").unwrap().len(), 0);
    assert_eq!(store.items("c").unwrap().len(), 2);
    let rows: i64 = store
        .db()
        .query_row("SELECT count(*) FROM archived", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);
    let by_size = keys("[history]\narchive_max_mb = 0");
    assert_eq!(store.retain(now, &by_size).unwrap().archives, 1);
    assert_eq!(store.storage().unwrap().archive_bytes, 0);
}

#[test]
fn orphaned_uploads_go_and_the_oldest_go_over_the_cap() {
    let dir = scratch("prune-files");
    let store = Store::open(&dir).unwrap();
    store.save(&sample("live", "live")).unwrap();
    let mb = vec![b'x'; 600 * 1024];
    for (thread, name) in [
        ("live", "1000-0-a.png"),
        ("live", "2000-0-b.png"),
        ("gone", "1500-0-c.png"),
    ] {
        fs::create_dir_all(dir.join("files").join(thread)).unwrap();
        fs::write(dir.join("files").join(thread).join(name), &mb).unwrap();
    }
    fs::create_dir_all(dir.join("files/fresh")).unwrap();
    fs::write(dir.join("files/fresh/90000000-0-d.png"), b"d").unwrap();
    let now = 2 * DAY;
    assert_eq!(store.storage().unwrap().files, 4);
    assert_eq!(store.retain(now, &keys("")).unwrap().files, 1);
    assert!(!dir.join("files/gone").exists());
    assert!(
        dir.join("files/fresh/90000000-0-d.png").is_file(),
        "a day's grace before its first save"
    );
    fs::remove_dir_all(dir.join("files/fresh")).unwrap();
    assert_eq!(
        store
            .retain(now, &keys("[history]\nfiles_max_mb = 1"))
            .unwrap()
            .files,
        1
    );
    assert!(!dir.join("files/live/1000-0-a.png").exists());
    assert!(dir.join("files/live/2000-0-b.png").is_file());
    let left = store.storage().unwrap();
    assert_eq!((left.files, left.files_bytes), (1, 600 * 1024));
}

#[test]
fn storage_counts_each_part_of_the_data_folder() {
    let dir = scratch("prune-storage");
    let store = Store::open(&dir).unwrap();
    closed(&store, "old", 40 * DAY, 2, "archived");
    closed(&store, "new", 70 * DAY, 3, "hot");
    fs::create_dir_all(dir.join("files/new")).unwrap();
    fs::write(dir.join("files/new/1-0-a.txt"), b"hello").unwrap();
    store.retain(75 * DAY, &keys("")).unwrap();
    let s = store.storage().unwrap();
    let zst = fs::metadata(dir.join("archive/threads-1970-02.jsonl.zst"))
        .unwrap()
        .len();
    assert_eq!(
        (
            s.threads,
            s.hot_items,
            s.archives,
            s.archive_bytes,
            s.files,
            s.files_bytes
        ),
        (2, 3, 1, zst, 1, 5)
    );
    assert!(s.hot_db_bytes > 0);
}

#[test]
fn a_removed_thread_leaves_nothing_for_a_new_one_with_its_id() {
    let dir = scratch("prune-remove");
    let store = Store::open(&dir).unwrap();
    closed(&store, "a", 10 * DAY, 2, "old");
    closed(&store, "b", 10 * DAY, 2, "other");
    assert_eq!(store.retain(75 * DAY, &keys("")).unwrap().items, 4);
    fs::create_dir_all(dir.join("files/a")).unwrap();
    fs::write(dir.join("files/a/1-0-a.png"), b"a").unwrap();
    store.remove("a").unwrap();
    assert!(!dir.join("files/a").exists());
    store.save(&sample("a", "new")).unwrap();
    assert_eq!(store.items("a").unwrap(), Vec::<Item>::new());
    assert_eq!(store.whole("a").unwrap(), Vec::<Item>::new());
    assert_eq!(found(&store, "old"), Vec::<(String, u64)>::new());
    assert_eq!(store.items("b").unwrap().len(), 2);
    assert_eq!(found(&store, "other").len(), 2);
}
