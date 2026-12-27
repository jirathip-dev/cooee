use super::*;
use crate::store::files::tests::{crash, crash_dir, item, scratch};

pub(in crate::store) fn ids(items: &[Item]) -> Vec<u64> {
    items.iter().map(|i| i.id).collect()
}

#[test]
fn items_replace_by_id_and_page_from_either_end() {
    let dir = scratch("items");
    let store = Store::open(&dir).unwrap();
    assert_eq!(ids(&store.items("a").unwrap()), [0; 0]);
    for id in [1, 3, 2, 4, 5] {
        store.append("a", &item(id, "tool", "pending")).unwrap();
    }
    store.append("a", &item(2, "tool", "done")).unwrap();
    store.append("b", &item(1, "you", "other")).unwrap();
    let all = store.items("a").unwrap();
    assert_eq!(ids(&all), [1, 2, 3, 4, 5]);
    assert_eq!(all[1], item(2, "tool", "done"));
    assert_eq!(ids(&store.page("a", Page::Last, 2).unwrap()), [4, 5]);
    assert_eq!(ids(&store.page("a", Page::Before(4), 2).unwrap()), [2, 3]);
    assert_eq!(ids(&store.page("a", Page::After(1), 2).unwrap()), [2, 3]);
    assert_eq!(ids(&store.page("a", Page::After(5), 2).unwrap()), [0; 0]);
    store.remove("a").unwrap();
    assert_eq!(ids(&store.items("a").unwrap()), [0; 0]);
    assert_eq!(store.items("b").unwrap().len(), 1);
    assert!(store.append("../x", &item(1, "you", "x")).is_err());
}

#[test]
fn a_stored_handoff_frame_row_or_plugin_card_reads_as_a_note() {
    let dir = scratch("retired-kinds");
    let store = Store::open(&dir).unwrap();
    let rows = [
        (
            1,
            "handoff",
            r#"{"id":1,"at":1,"kind":"handoff","text":"Sign in","outcome":"waiting"}"#,
        ),
        (
            2,
            "frame",
            r#"{"id":2,"at":2,"kind":"frame","text":"click","name":"2-ab","asked":true}"#,
        ),
        (
            3,
            "row",
            r#"{"id":3,"at":3,"kind":"row","plugin":"drover","key":"k","text":"merged","block":{}}"#,
        ),
        (
            4,
            "approval",
            r#"{"id":4,"at":4,"kind":"approval","tool":"Deploy?","options":[],"plugin":"drover","line":"applied"}"#,
        ),
        (
            5,
            "approval",
            r#"{"id":5,"at":5,"kind":"approval","tool":"Merge?","options":[],"plugin":"drover"}"#,
        ),
    ];
    for (id, kind, body) in rows {
        store
            .db()
            .execute(
                "INSERT INTO items (thread, id, at, kind, body) VALUES ('a', ?1, ?1, ?2, ?3)",
                params![id, kind, body],
            )
            .unwrap();
    }
    let bodies: Vec<Body> = store
        .items("a")
        .unwrap()
        .into_iter()
        .map(|i| i.body)
        .collect();
    let note = |text: &str| Body::Note {
        text: text.to_owned(),
    };
    assert_eq!(
        bodies,
        [
            note("Sign in"),
            note("click"),
            note("merged"),
            note("applied"),
            note("Merge?")
        ]
    );
}

#[test]
fn the_index_holds_message_text_only_and_finds_thai() {
    let dir = scratch("index");
    let store = Store::open(&dir).unwrap();
    store
        .append("a", &item(1, "you", "ช่วยหาสูตรต้มยำกุ้ง"))
        .unwrap();
    store
        .append("a", &item(2, "tool", "cat ต้มยำ.txt secret"))
        .unwrap();
    store
        .append("a", &item(3, "agent", "สูตรต้มยำกุ้งน้ำข้น"))
        .unwrap();
    store
        .append("a", &item(3, "agent", "สูตรต้มยำกุ้งน้ำใส"))
        .unwrap();
    let found = |words: &[&str]| {
        let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
        let mut got = Vec::new();
        store
            .said(&words, |t, i| {
                got.push((t.to_owned(), i.id));
                true
            })
            .unwrap();
        got
    };
    assert_eq!(found(&[]), [("a".to_owned(), 3), ("a".to_owned(), 1)]);
    assert_eq!(found(&["ต้มยำ"]), [("a".to_owned(), 3), ("a".to_owned(), 1)]);
    assert_eq!(found(&["น้ำใส"]), [("a".to_owned(), 3)]);
    assert!(
        found(&["น้ำข้น"]).is_empty(),
        "the replaced version left the index"
    );
    assert!(found(&["secret"]).is_empty(), "tool output is not indexed");
}

#[test]
fn said_matches_percent_and_underscore_literally() {
    let dir = scratch("index-like");
    let store = Store::open(&dir).unwrap();
    store
        .append("a", &item(1, "you", "50% off my_file"))
        .unwrap();
    store
        .append("a", &item(2, "you", "5000 off myxfile"))
        .unwrap();
    for words in [["50%"], ["my_file"], ["\\"]] {
        let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
        let mut got = Vec::new();
        store
            .said(&words, |_, i| {
                got.push(i.id);
                true
            })
            .unwrap();
        let want: &[u64] = if words[0] == "\\" { &[] } else { &[1] };
        assert_eq!(got, want, "{words:?}");
    }
}

#[test]
fn a_kill_mid_append_keeps_every_acknowledged_item() {
    let dir = scratch("crash-append");
    crash("store::items::tests::crash_append_child", &dir);
    let store = Store::open(&dir).unwrap();
    let want: Vec<Item> = (1..=100).map(|n| item(n, "agent", "kept")).collect();
    assert_eq!(store.items("a").unwrap(), want);
}

#[test]
#[ignore = "the child process of a_kill_mid_append_keeps_every_acknowledged_item"]
fn crash_append_child() {
    let Some(dir) = crash_dir() else { return };
    let store = Store::open(&dir).unwrap();
    for n in 1..=100 {
        store.append("a", &item(n, "agent", "kept")).unwrap();
    }
    let mut db = store.db();
    let tx = db.transaction().unwrap();
    put(&tx, &store.path, "a", &item(101, "agent", "torn")).unwrap();
    std::process::abort();
}

#[test]
fn a_newer_version_s_item_reads_and_is_stored_again_whole() {
    let dir = scratch("newer-kind");
    let store = Store::open(&dir).unwrap();
    store.append("a", &item(1, "you", "hi")).unwrap();
    let newer = r#"{"id":2,"at":2,"seq":0,"kind":"hologram","beams":[1,2],"reactions":[]}"#;
    let mut read = read(newer).unwrap();
    store.append("a", &read).unwrap();
    read.reactions.push(cooee_proto::Reacted {
        by: "owner".to_owned(),
        emoji: "👍".to_owned(),
    });
    store.append("a", &read).unwrap();
    let items = store.items("a").unwrap();
    assert_eq!(ids(&items), [1, 2]);
    assert_eq!(items[1], read);
    let row = serde_json::to_value(&items[1]).unwrap();
    assert_eq!(row["kind"], "hologram");
    assert_eq!(row["beams"], serde_json::json!([1, 2]));
}

#[test]
fn what_waits_is_found_whatever_its_kind_also_in_an_older_database() {
    let dir = scratch("waits");
    let newer = |id: u64, kind: &str, waits: bool| -> Item {
        let body = serde_json::json!({ "id": id, "at": id, "kind": kind, "waits": waits });
        serde_json::from_value(body).unwrap()
    };
    let store = Store::open(&dir).unwrap();
    store.db().execute_batch("DROP INDEX items_waits").unwrap();
    let torn =
        "INSERT INTO items (thread, id, at, kind, body) VALUES ('b', 1, 1, 'note', '{ torn')";
    store.db().execute_batch(torn).unwrap();
    for item in [
        newer(1, "retina", true),
        newer(2, "retina", false),
        newer(3, "tool", true),
        item(4, "agent", "one"),
        item(5, "agent", "two"),
    ] {
        store.append("a", &item).unwrap();
    }
    drop(store);
    let store = Store::open(&dir).unwrap();
    assert_eq!(ids(&store.glance("a", 0).unwrap().0), [1, 3, 5]);
    let (page, older, asks) = store.tail("a", 1).unwrap();
    assert_eq!((ids(&page), older, ids(&asks)), (vec![5], 4, vec![1, 3]));
    let plan = format!("EXPLAIN QUERY PLAN SELECT body FROM items WHERE thread = 'a' AND {WAITS}");
    let plan: String = store
        .db()
        .query_row(&plan, [], |r| r.get("detail"))
        .unwrap();
    assert!(plan.contains("items_waits"), "{plan}");
    store.append("a", &newer(1, "retina", false)).unwrap();
    assert_eq!(ids(&store.glance("a", 0).unwrap().0), [3, 5]);
}
