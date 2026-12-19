use std::{env, process::Stdio, thread};

use super::*;
use crate::{Item, Message, Role};

pub(in crate::store) fn scratch(name: &str) -> PathBuf {
    let dir = crate::scratch::owned(
        env::temp_dir().join(format!("cooee-store-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&dir).ok();
    dir
}

pub(in crate::store) fn sample(id: &str, title: &str) -> Thread {
    let text = "สวัสดีครับ ".repeat(200);
    Thread {
        id: id.into(),
        title: title.into(),
        messages: vec![Message {
            role: Role::User,
            text,
        }],
        ..Thread::default()
    }
}

#[test]
fn save_then_load_round_trips_and_leaves_no_temp() {
    let dir = scratch("round-trip");
    let store = Store::open(&dir).unwrap();
    store.save(&sample("a", "first")).unwrap();
    store.save(&sample("a", "second")).unwrap();
    assert_eq!(store.load("a").unwrap(), sample("a", "second"));
    assert_eq!(store.ids().unwrap(), ["a"]);
    assert!(!dir.join("threads/a.json.tmp").exists());
}

pub(in crate::store) fn item(id: u64, kind: &str, text: &str) -> Item {
    let body = match kind {
        "you" => serde_json::json!({ "text": text, "random_id": "r" }),
        "agent" => serde_json::json!({ "text": text, "stop_reason": "end_turn" }),
        _ => serde_json::json!({ "call": "c", "title": text, "status": "completed" }),
    };
    let mut v = serde_json::json!({ "id": id, "at": id, "kind": kind });
    v.as_object_mut()
        .unwrap()
        .extend(body.as_object().unwrap().clone());
    serde_json::from_value(v).unwrap()
}

pub(in crate::store) fn crash(child: &str, dir: &Path) {
    let status = crate::runner::command(env::current_exe().unwrap())
        .args(["--exact", child, "--ignored", "--test-threads=1"])
        .env("COOEE_CRASH_DIR", dir)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success(), "{child} must die mid-write");
}

pub(in crate::store) fn crash_dir() -> Option<PathBuf> {
    crate::env_var("COOEE_CRASH_DIR").map(PathBuf::from)
}

#[test]
fn an_items_file_imports_once_and_skips_a_torn_line() {
    let dir = scratch("import");
    fs::create_dir_all(dir.join("threads")).unwrap();
    let lines: String = [
        item(1, "you", "hi"),
        item(2, "tool", "a"),
        item(2, "tool", "b"),
    ]
    .iter()
    .map(|i| serde_json::to_string(i).unwrap() + "\n")
    .collect();
    fs::write(dir.join("threads/a.jsonl"), lines + "{\"torn").unwrap();
    let want = [item(1, "you", "hi"), item(2, "tool", "b")];
    assert_eq!(Store::open(&dir).unwrap().items("a").unwrap(), want);
    assert!(!dir.join("threads/a.jsonl").exists());
    assert!(dir.join("threads/a.jsonl.imported").exists());
    let store = Store::open(&dir).unwrap();
    assert_eq!(store.items("a").unwrap(), want);
    store.remove("a").unwrap();
    assert!(!dir.join("threads/a.jsonl.imported").exists());
}

#[test]
fn a_bad_file_in_threads_is_skipped_and_kept_and_the_rest_still_open() {
    let dir = scratch("import-bad");
    fs::create_dir_all(dir.join("threads")).unwrap();
    let good = serde_json::to_string(&item(1, "you", "hi")).unwrap();
    let file = dir.join("threads/a.jsonl");
    fs::write(&file, format!("{good}\n{{\"bad\": 1}}\n{good}\n")).unwrap();
    fs::write(dir.join("threads/bad name.jsonl"), format!("{good}\n")).unwrap();
    fs::write(dir.join("threads/b.jsonl"), format!("{good}\n")).unwrap();
    fs::write(
        dir.join("threads/n.json"),
        r#"{"format":3,"thread":{"id":"n"}}"#,
    )
    .unwrap();
    fs::write(dir.join("threads/x.json"), "{not json").unwrap();
    let store = Store::open(&dir).unwrap();
    assert!(file.exists());
    assert!(!dir.join("threads/a.jsonl.imported").exists());
    assert_eq!(store.items("a").unwrap(), Vec::<Item>::new());
    assert!(dir.join("threads/bad name.jsonl").exists());
    assert_eq!(store.items("b").unwrap(), [item(1, "you", "hi")]);
    assert!(matches!(
        store.load("n"),
        Err(StoreError::Newer { found: 3, .. })
    ));
}

#[test]
fn a_kill_mid_import_keeps_the_files_and_imports_again() {
    let dir = scratch("crash-import");
    fs::create_dir_all(dir.join("threads")).unwrap();
    for t in ["a", "b"] {
        let lines: String = (1..=50)
            .map(|n| serde_json::to_string(&item(n, "you", t)).unwrap() + "\n")
            .collect();
        fs::write(dir.join(format!("threads/{t}.jsonl")), lines).unwrap();
    }
    crash("store::files::tests::crash_import_child", &dir);
    assert!(dir.join("threads/a.jsonl").exists() && dir.join("threads/b.jsonl").exists());
    let store = Store::open(&dir).unwrap();
    for t in ["a", "b"] {
        let want: Vec<Item> = (1..=50).map(|n| item(n, "you", t)).collect();
        assert_eq!(store.items(t).unwrap(), want, "{t}");
    }
}

#[test]
#[ignore = "the child process of a_kill_mid_import_keeps_the_files_and_imports_again"]
fn crash_import_child() {
    let Some(dir) = crash_dir() else { return };
    let threads = dir.join("threads");
    let (a, b) = (threads.join("a.jsonl"), threads.join("b.jsonl"));
    let (aside_a, aside_b) = (dir.join("a.jsonl"), dir.join("b.jsonl"));
    fs::rename(&a, &aside_a).unwrap();
    fs::rename(&b, &aside_b).unwrap();
    let store = Store::open(&dir).unwrap();
    fs::rename(&aside_a, &a).unwrap();
    fs::rename(&aside_b, &b).unwrap();
    let mut db = store.db();
    let tx = db.transaction().unwrap();
    for n in 1..=50 {
        put(&tx, &store.path, "a", &item(n, "you", "a")).unwrap();
    }
    tx.commit().unwrap();
    let tx = db.transaction().unwrap();
    for n in 1..=25 {
        put(&tx, &store.path, "b", &item(n, "you", "b")).unwrap();
    }
    std::process::abort();
}

#[test]
fn bad_ids_and_newer_formats_are_refused() {
    let dir = scratch("refused");
    let store = Store::open(&dir).unwrap();
    for id in ["", "../x", "a/b", "a.json", &"x".repeat(65)] {
        assert!(
            matches!(store.save(&sample(id, "t")), Err(StoreError::InvalidId(_))),
            "{id:?}"
        );
    }
    fs::write(
        dir.join("threads/n.json"),
        r#"{"format":3,"thread":{"id":"n","future":true}}"#,
    )
    .unwrap();
    assert!(matches!(
        store.load("n"),
        Err(StoreError::Newer { found: 3, .. })
    ));
}

#[test]
fn concurrent_saves_of_one_thread_never_tear() {
    let dir = scratch("concurrent");
    let store = Store::open(&dir).unwrap();
    thread::scope(|s| {
        for i in 0..8 {
            let store = &store;
            s.spawn(move || {
                for j in 0..25 {
                    store.save(&sample("c", &format!("{i}-{j}"))).unwrap();
                }
            });
        }
    });
    assert_eq!(store.load("c").unwrap().messages, sample("c", "").messages);
}

#[test]
fn crash_between_temp_write_and_rename_keeps_old_file() {
    let dir = scratch("crash");
    let store = Store::open(&dir).unwrap();
    store.save(&sample("a", "old")).unwrap();
    crash("store::files::tests::crash_child", &dir);
    assert!(
        dir.join("threads/a.json.tmp").exists(),
        "the child got as far as the temp file"
    );
    assert_eq!(store.load("a").unwrap(), sample("a", "old"));
    assert_eq!(store.ids().unwrap(), ["a"]);
    store.save(&sample("a", "new")).unwrap();
    assert_eq!(store.load("a").unwrap(), sample("a", "new"));
}

#[test]
#[ignore = "the child process of crash_between_temp_write_and_rename_keeps_old_file"]
fn crash_child() {
    let Some(dir) = crash_dir() else { return };
    let store = Store::open(&dir).unwrap();
    store.stage(&sample("a", "new")).unwrap();
    std::process::abort();
}

#[test]
fn an_open_workflow_thread_is_closed_and_archived_once_on_open() {
    let dir = scratch("retire-workflow");
    let threads = dir.join("threads");
    fs::create_dir_all(&threads).unwrap();
    let open = serde_json::json!({ "format": 2, "thread": { "id": "old", "title": "cooee #33", "messages": [], "terminal": "drover-33", "workflow": { "source": "drover", "group": "cooee", "item": "#33" } } });
    fs::write(threads.join("old.json"), open.to_string()).unwrap();
    let closed_raw = serde_json::json!({ "format": 2, "thread": { "id": "done", "title": "cooee #32", "messages": [], "terminal": "drover-32", "closed": true, "archived": true, "workflow": { "source": "drover" } } }).to_string();
    fs::write(threads.join("done.json"), &closed_raw).unwrap();

    let first = Store::open(&dir).unwrap();
    let old = first.load("old").unwrap();
    assert!(old.closed && old.archived, "{old:?}");
    let after_first = fs::read_to_string(threads.join("old.json")).unwrap();
    assert!(!after_first.contains("workflow"), "{after_first}");
    assert_eq!(
        fs::read_to_string(threads.join("done.json")).unwrap(),
        closed_raw
    );
    let mtime = fs::metadata(threads.join("old.json"))
        .unwrap()
        .modified()
        .unwrap();
    drop(first);

    let _second = Store::open(&dir).unwrap();
    assert_eq!(
        fs::read_to_string(threads.join("old.json")).unwrap(),
        after_first
    );
    assert_eq!(
        fs::metadata(threads.join("old.json"))
            .unwrap()
            .modified()
            .unwrap(),
        mtime
    );
}
