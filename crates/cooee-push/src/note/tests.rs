use cooee_core::{Item, Turn};

use super::*;

pub(crate) fn test_note() -> Note {
    Note {
        title: "Fix the build".to_owned(),
        body: "needs you".to_owned(),
        tag: "t1".to_owned(),
        url: "/t/t1".to_owned(),
        item: 7,
        category: Category::Open,
        level: Level::Active,
    }
}

fn thread() -> Thread {
    Thread {
        id: "t1".to_owned(),
        title: "Fix the build".to_owned(),
        agent: "codex".to_owned(),
        ..Thread::default()
    }
}

fn turn(state: &str, note: Option<&str>) -> Change {
    Change::State(Turn {
        state: state.to_owned(),
        note: note.map(str::to_owned),
        ..Turn::default()
    })
}

#[test]
fn only_an_approval_the_agent_can_deny_asks_for_text_from_its_push() {
    let reject = cooee_core::shed_proto::ApprovalOption {
        id: "reject".to_owned(),
        name: "Reject".to_owned(),
        kind: "reject_once".to_owned(),
    };
    let says = |options: Vec<_>| {
        let ask = Change::Item(Item {
            id: 3,
            at: 3,
            seq: 2,
            speaker: String::new(),
            reactions: Vec::new(),
            body: Body::Approval {
                tool: "Edit src/lib.rs".to_owned(),
                options,
                tapped: None,
                chosen: None,
                card: cooee_core::Card::default(),
            },
        });
        let n = note(&thread(), &Chat::default(), &ask, "working", true, 0);
        n.unwrap().category == Category::Approval
    };
    assert!(says(vec![reject]));
    assert!(!says(Vec::new()));
}

fn finished_chat() -> Chat {
    let mut chat = Chat::default();
    chat.push(
        1,
        0,
        Body::You {
            text: "hi".to_owned(),
            random_id: "r".to_owned(),
            files: Vec::new(),
            routine: None,
            via: None,
            aside: false,
        },
    );
    chat.push(
        2,
        1,
        Body::Agent {
            text: "\n**All** tests pass.\nMore.".to_owned(),
            stop_reason: "end_turn".to_owned(),
        },
    );
    chat
}

fn approval(tapped: Option<&str>) -> Change {
    Change::Item(Item {
        id: 3,
        at: 3,
        seq: 2,
        speaker: String::new(),
        reactions: Vec::new(),
        body: Body::Approval {
            tool: "Edit src/lib.rs".to_owned(),
            options: Vec::new(),
            tapped: tapped.map(str::to_owned),
            chosen: None,
            card: cooee_core::Card::default(),
        },
    })
}

fn n(body: &str, item: u64) -> Note {
    Note {
        title: "Fix the build".to_owned(),
        body: body.to_owned(),
        tag: "t1".to_owned(),
        url: "/t/t1".to_owned(),
        item,
        category: Category::Open,
        level: Level::Active,
    }
}

#[test]
fn a_push_for_each_trigger_and_none_otherwise() {
    let chat = finished_chat();
    let t = thread();
    let at = |change: &Change, was, watched| note(&t, &chat, change, was, watched, 0);
    assert_eq!(
        at(&approval(None), "working", true),
        Some(Note {
            level: Level::TimeSensitive,
            ..n("needs you · codex: Edit src/lib.rs", 3)
        })
    );
    assert_eq!(at(&approval(Some("allow")), "working", false), None);
    assert_eq!(
        at(&turn("done", None), "working", false),
        Some(Note {
            category: Category::Reply,
            ..n("done · codex: All tests pass.", 2)
        })
    );
    assert_eq!(at(&turn("done", None), "working", true), None);
    assert_eq!(at(&turn("done", None), "done", false), None);
    assert_eq!(
        at(&turn("error", Some("rate limited")), "working", true),
        Some(n("didn't work · codex: rate limited", 2))
    );
    assert_eq!(at(&turn("working", None), "done", false), None);
    assert_eq!(at(&Change::Text("x".to_owned()), "working", false), None);
    assert_eq!(
        serde_json::to_value(n("x", 2)).unwrap(),
        serde_json::json!({"title": "Fix the build", "body": "x", "tag": "t1", "url": "/t/t1", "item": 2})
    );
}

#[test]
fn a_muted_thread_sends_no_push_until_its_mute_ends() {
    let chat = finished_chat();
    let muted = Thread {
        muted: 5_000,
        ..thread()
    };
    let ask = approval(None);
    assert_eq!(note(&muted, &chat, &ask, "working", true, 4_999), None);
    let done = turn("done", None);
    assert_eq!(note(&muted, &chat, &done, "working", false, 4_999), None);
    assert!(note(&muted, &chat, &ask, "working", true, 5_000).is_some());
    assert!(note(&thread(), &chat, &ask, "working", true, 4_999).is_some());
}
