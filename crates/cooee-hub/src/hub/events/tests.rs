use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use cooee_core::shed_proto::{EventKind, Reported};

use super::super::tests::{event, hub, joined, scratch, seed, text, texts};
use super::super::*;

#[test]
fn r15_a_turn_idle_30_minutes_is_surfaced_as_needs_you() {
    let dir = scratch("stuck");
    seed(&dir, "idle", "");
    let hub = hub(&dir);
    let working = Reported {
        state: "working".to_owned(),
        ..Reported::default()
    };
    hub.apply(event("idle", 1, EventKind::State(Box::new(working))));
    let state = |hub: &Hub| hub.thread("idle").unwrap().1;
    let t0 = now();
    hub.watch(t0 + STUCK - 60_000);
    assert_eq!(state(&hub).state, "working");
    let (_, rx) = hub.subscribe("idle", "").unwrap();
    hub.watch(t0 + STUCK + 1);
    let turn = state(&hub);
    assert_eq!(
        (turn.state.as_str(), turn.note.as_deref()),
        ("blocked", Some("no progress for 30 minutes"))
    );
    hub.watch(t0 + 2 * STUCK);
    assert_eq!(rx.len(), 1);
    assert_eq!(hub.list()[0].state, "blocked");
    hub.apply(event("idle", 2, text("w")));
    assert_eq!(state(&hub).state, "working");
}

#[test]
fn a_busy_thread_does_not_hold_up_another_threads_event() {
    let call = |n: u64, status: &str| EventKind::ToolCall {
        id: format!("call-{}", n / 3),
        title: "ls".to_owned(),
        status: status.to_owned(),
        kind: None,
        locations: Vec::new(),
        raw_input: None,
        parent_call: None,
        exit_code: None,
        output: None,
    };
    let dir = scratch("head-of-line");
    seed(&dir, "busy", "");
    seed(&dir, "quiet", "");
    let hub = hub(&dir);
    hub.agents().ok();
    for n in 0..1000 {
        let status = ["pending", "in_progress", "completed"][usize::try_from(n % 3).unwrap()];
        hub.apply(event("busy", n + 1, call(n, status)));
    }
    let busy = lock(&hub.terminals).get("cooee-busy").cloned().unwrap();
    let held = lock(&busy);
    let (landed, heard) = mpsc::channel();
    let quiet = Arc::clone(&hub);
    let applying = thread::spawn(move || {
        quiet.apply(event("quiet", 1, call(0, "pending")));
        landed.send(()).unwrap();
    });
    let waited = heard.recv_timeout(Duration::from_secs(10));
    drop(held);
    applying.join().unwrap();
    assert!(waited.is_ok(), "quiet's event waited for busy's thread");
    assert_eq!(hub.slice("quiet", None, 10, 0).unwrap().items.len(), 1);
    assert_eq!(hub.slice("busy", None, 500, 0).unwrap().items.len(), 334);
}

#[test]
fn a_reply_delivers_its_text_before_its_item_and_replays_only_the_item() {
    let dir = scratch("coalesce");
    seed(&dir, "t", "");
    let hub = hub(&dir);
    let before = hub.slice("t", None, 10, 0).unwrap().cursor;
    let mut rx = hub.subscribe("t", &before).unwrap().1;
    for (seq, chunk) in (1..).zip(["Do", "n", "e."]) {
        hub.apply(event("t", seq, text(chunk)));
    }
    let reply = EventKind::Reply {
        text: "Done.".to_owned(),
        stop_reason: "end_turn".to_owned(),
    };
    hub.apply(event("t", 4, reply));
    let outs = texts(&mut rx);
    let item = outs.iter().position(|o| o.event.name() == "item").unwrap();
    assert_eq!(joined(outs.get(..item).unwrap()), "Done.");
    assert_eq!(joined(outs.get(item..).unwrap()), "");
    assert_eq!(lock(&lock(&hub.threads)["t"]).unsent, "");

    let Resume::Replay(replayed) = hub.subscribe("t", &before).unwrap().0 else {
        panic!("reset");
    };
    let events: Vec<&str> = replayed.iter().map(|o| o.event.name()).collect();
    assert!(
        events.contains(&"item") && !events.contains(&"text"),
        "{events:?}"
    );
}

#[test]
fn a_failed_starts_closed_terminal_leaves_it_unconnected_saying_why() {
    let dir = scratch("unconnected");
    seed(&dir, "failed", "");
    let hub = hub(&dir);
    hub.slice("failed", None, 100, 0).unwrap();
    {
        let live = hub.live("failed").unwrap();
        let mut l = lock(&live);
        "unconnected".clone_into(&mut l.chat.turn.state);
        l.chat.turn.note = Some("fake stopped: signed out".to_owned());
    }
    hub.apply(event("failed", 1, EventKind::Killed));
    hub.apply(event("failed", 2, EventKind::Exited { code: Some(1) }));
    let turn = hub.thread("failed").unwrap().1;
    assert_eq!(
        (turn.state.as_str(), turn.note.as_deref()),
        ("unconnected", Some("fake stopped: signed out"))
    );
    let items = hub.slice("failed", None, 100, 0).unwrap().items;
    assert!(items.is_empty(), "{items:?}");
}
