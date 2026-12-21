use super::*;
use crate::{
    Store,
    store::files::tests::{crash, crash_dir, item, scratch},
};

#[test]
fn a_send_to_a_stopped_writer_fails_and_leaves_nothing_pending() {
    let (jobs, next) = mpsc::channel();
    drop(next);
    let writer = Writer {
        jobs,
        path: PathBuf::from("cooee.db"),
        pending: Pending::default(),
        commits: Arc::default(),
    };
    assert!(
        writer
            .send(Some(("a".into(), item(1, "you", "hi"))), false)
            .is_err()
    );
    assert_eq!(lock(&writer.pending).get("a"), Some(&0));
}

#[test]
fn three_hundred_queued_tool_versions_take_at_most_ten_syncs() {
    let dir = scratch("batch");
    let store = Store::open(&dir).unwrap();
    let before = store.writer.commits.load(Ordering::Relaxed);
    for n in 0..300 {
        store
            .queue("a", &item(n / 3 + 1, "tool", "pending"))
            .unwrap();
    }
    store.writer.flush();
    let syncs = store.writer.commits.load(Ordering::Relaxed) - before;
    assert!((1..=10).contains(&syncs), "{syncs} syncs");
    assert_eq!(store.items("a").unwrap().len(), 100);
}

#[test]
fn batch_coalesces_queued_writes_and_a_waiter_wakes_it_immediately() {
    let (tx, rx) = mpsc::channel();
    let (res_tx, res_rx) = mpsc::channel();
    let first = Job {
        write: Some(("a".into(), item(1, "tool", "v1"))),
        done: None,
    };
    let worker = thread::spawn(move || {
        let jobs = batch(first, &rx, Duration::from_secs(5));
        res_tx.send(jobs.len()).unwrap();
    });
    for id in 2..=5 {
        tx.send(Job {
            write: Some(("a".into(), item(id, "tool", "v"))),
            done: None,
        })
        .unwrap();
    }
    assert!(matches!(res_rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
    let (done_tx, _done_rx) = mpsc::channel();
    tx.send(Job {
        write: None,
        done: Some(done_tx),
    })
    .unwrap();
    let count = res_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    worker.join().unwrap();
    assert_eq!(count, 6);
}

#[test]
fn batch_flushes_at_max_batch_even_without_a_waiter() {
    let (tx, rx) = mpsc::channel();
    let first = Job {
        write: Some(("a".into(), item(1, "tool", "v"))),
        done: None,
    };
    for id in 2..=(u64::try_from(MAX_BATCH).unwrap() + 5) {
        tx.send(Job {
            write: Some(("a".into(), item(id, "tool", "v"))),
            done: None,
        })
        .unwrap();
    }
    let got = batch(first, &rx, Duration::from_secs(60));
    assert_eq!(got.len(), MAX_BATCH);
    assert_eq!(rx.try_iter().count(), 5);
}

#[test]
fn a_kill_before_the_batch_syncs_keeps_every_acknowledged_message() {
    let dir = scratch("crash-batch");
    crash("store::writer::tests::crash_batch_child", &dir);
    let store = Store::open(&dir).unwrap();
    let items = store.items("a").unwrap();
    let kept: Vec<u64> = items.iter().map(|i| i.id).filter(|n| *n <= 100).collect();
    assert_eq!(kept, (1..=100).collect::<Vec<_>>());
    let mut said = items.iter().filter(|i| i.id % 2 == 0 && i.id <= 100);
    assert!(said.all(|i| *i == item(i.id, "you", "kept")));
}

#[test]
fn dropping_the_store_keeps_every_queued_item() {
    let dir = scratch("drop-flush");
    crash("store::writer::tests::drop_flush_child", &dir);
    let items = Store::open(&dir).unwrap().items("a").unwrap();
    assert_eq!(items.len(), 1000);
}

#[test]
#[ignore = "the child process of dropping_the_store_keeps_every_queued_item"]
fn drop_flush_child() {
    let Some(dir) = crash_dir() else { return };
    let store = Store::open(&dir).unwrap();
    for n in 1..=1000 {
        store.queue("a", &item(n, "tool", "queued")).unwrap();
    }
    drop(store);
    std::process::exit(1);
}

#[test]
#[ignore = "the child process of a_kill_before_the_batch_syncs_keeps_every_acknowledged_message"]
fn crash_batch_child() {
    let Some(dir) = crash_dir() else { return };
    let store = Store::open(&dir).unwrap();
    for n in 1..=50 {
        for k in 0..20 {
            store
                .queue("a", &item(n * 2 - 1, "tool", &format!("v{k}")))
                .unwrap();
        }
        store.append("a", &item(n * 2, "you", "kept")).unwrap();
    }
    for n in 0..1000 {
        store
            .queue("a", &item(1000 + n, "tool", "unsynced"))
            .unwrap();
    }
    std::process::abort();
}
