use cooee_birds::BirdLook;
use cooee_ffi::StreamEvent;
use cooee_proto::{BirdMood, BirdSpecies, ChatCard};
use serde_json::json;

use super::*;
use crate::shared::markdown::{Block, Span};

const NOW: Clock = Clock {
    now_ms: 72_000,
    offset_min: 0,
};

fn slice(items: &serde_json::Value, state: &str, text: &str) -> Slice {
    serde_json::from_value(
        json!({"items": items, "skipped_before": 0, "skipped_after": 0,
        "turn": {"text": text, "state": state}, "cursor": "b.1", "queue": []}),
    )
    .unwrap()
}

fn chat(items: &serde_json::Value, state: &str, text: &str) -> Chat {
    let bird = BirdLook::new(BirdSpecies::Galah, 0);
    Chat::new(
        "t1",
        ("Kestrel Q3", "Analyst"),
        bird,
        slice(items, state, text),
    )
}

fn event(name: &str, data: &serde_json::Value) -> StreamEvent {
    StreamEvent::parse(name, &data.to_string())
        .unwrap()
        .unwrap()
}

fn you(id: u64, at: u64, text: &str) -> serde_json::Value {
    json!({"id": id, "at": at, "kind": "you", "text": text, "random_id": format!("r{id}"), "files": ["q3-deck.pdf"]})
}

fn tool(id: u64, kind: &str, title: &str, status: &str) -> serde_json::Value {
    json!({"id": id, "at": 1, "kind": "tool", "call": "c", "title": title, "action": kind, "status": status})
}

fn approval(id: u64, title: &str) -> serde_json::Value {
    json!({"id": id, "at": 1, "kind": "approval", "tool": title,
        "options": [{"id": "allow", "name": "Allow once", "kind": "allow_once"},
                    {"id": "deny", "name": "Deny", "kind": "reject_once"}]})
}

#[test]
fn a_slice_reads_as_the_designs_rows() {
    let items = json!([you(1, 0, "Summarise"), tool(2, "search", "sec.gov 10-Q", "completed"),
        {"id": 3, "at": 2, "kind": "agent", "text": "Q3 was **$4.1M**", "stop_reason": "end_turn"},
        tool(4, "read", "page 9", "in_progress")]);
    let rows = chat(&items, "working", "Checking").rows(NOW);
    assert_eq!(rows[0], Row::Day("Today 0:00".into()));
    assert_eq!(
        rows[1],
        Row::You {
            text: "Summarise".into(),
            files: vec![cooee_proto::SentFile::own("q3-deck.pdf")],
            mark: Mark {
                item: 1,
                emojis: Vec::new()
            }
        }
    );
    assert_eq!(
        rows[2],
        Row::Speaker {
            name: "Analyst".into()
        }
    );
    assert_eq!(
        rows[3],
        Row::Tool {
            verb: "search".into(),
            subject: "sec.gov 10-Q".into(),
            status: ToolStatus::Done
        }
    );
    assert!(matches!(
        &rows[4],
        Row::Agent {
            streaming: false,
            ..
        }
    ));
    let Row::Agent {
        blocks,
        streaming: true,
        ..
    } = &rows[5]
    else {
        panic!("not streaming: {:?}", rows[5])
    };
    let first = Span {
        text: "Checking".into(),
        bold: false,
        italic: false,
        code: false,
    };
    assert_eq!(blocks[0], Block::Paragraph(vec![first]));
    assert_eq!(
        rows.len(),
        6,
        "the running tool shows in the status line only"
    );
}

#[test]
fn events_stream_text_then_the_item_replaces_it() {
    let mut c = chat(&json!([you(1, 0, "hi")]), "working", "");
    assert_eq!(c.mood(), BirdMood::Thinking);
    assert_eq!(
        c.apply(event("text", &json!({"text": "Hel"}))),
        Effect::None
    );
    c.apply(event("text", &json!({"text": "lo"})));
    assert_eq!(c.mood(), BirdMood::Speaking);
    let rows = c.rows(NOW);
    assert!(matches!(&rows[3], Row::Agent { streaming: true, blocks, .. } if blocks.len() == 1));
    c.apply(event(
        "item",
        &json!({"id": 2, "at": 3, "kind": "agent", "text": "Hello", "stop_reason": "end_turn"}),
    ));
    c.apply(event("state", &json!({"text": "", "state": "done"})));
    let rows = c.rows(NOW);
    assert!(matches!(
        rows.last(),
        Some(Row::Agent {
            streaming: false,
            ..
        })
    ));
    assert_eq!(
        (rows.len(), c.mood(), c.queues()),
        (4, BirdMood::Idle, false)
    );
}

#[test]
fn an_item_changes_in_place_and_a_running_tool_works() {
    let mut c = chat(&json!([you(1, 0, "go")]), "working", "");
    c.apply(event("item", &tool(2, "run", "cargo test", "in_progress")));
    assert_eq!(c.mood(), BirdMood::Working);
    c.apply(event("item", &tool(2, "run", "cargo test", "failed")));
    let tools = c
        .rows(NOW)
        .into_iter()
        .filter(|r| matches!(r, Row::Tool { .. }))
        .count();
    assert_eq!(tools, 1);
    assert!(c.rows(NOW).contains(&Row::Tool {
        verb: "run".into(),
        subject: "cargo test".into(),
        status: ToolStatus::Failed
    }));
}

#[test]
fn a_sent_message_stays_unsent_until_its_item_arrives_and_queued_ones_show() {
    let mut c = chat(&json!([]), "working", "");
    assert!(c.queues());
    c.sending("r7", "also Q2");
    assert!(c.rows(NOW).contains(&Row::Unsent {
        text: "also Q2".into()
    }));
    c.apply(event(
        "queue",
        &json!([{"text": "also Q2", "random_id": "r7"}]),
    ));
    c.sent("r7");
    let rows = c.rows(NOW);
    assert!(rows.contains(&Row::Queued {
        text: "also Q2".into(),
        random_id: "r7".into()
    }));
    assert!(!rows.iter().any(|r| matches!(r, Row::Unsent { .. })));
    c.sending("r8", "now");
    c.apply(event(
        "item",
        &json!({"id": 9, "at": 0, "kind": "you", "text": "now", "random_id": "r8"}),
    ));
    assert!(!c.rows(NOW).iter().any(|r| matches!(r, Row::Unsent { .. })));
}

#[test]
fn an_approval_is_cores_typed_card_and_reset_and_changed_ask_for_reloads() {
    let mut c = chat(&json!([]), "blocked", "");
    c.apply(event("item", &approval(5, "fetch sec.gov")));
    let rows = c.rows(NOW);
    let Some(Row::Card { thread, card, .. }) = rows.last() else {
        panic!("no card");
    };
    assert_eq!(thread, "t1");
    let ChatCard::Approval { ask, .. } = card.as_ref() else {
        panic!("no card: {rows:?}")
    };
    assert_eq!((ask.item, ask.options.len()), (5, 2));
    assert_eq!(c.mood(), BirdMood::NeedsYou);
    assert_eq!(c.apply(StreamEvent::Reset), Effect::Reload);
    assert_eq!(c.apply(StreamEvent::Changed), Effect::Home);
}

#[test]
fn room_asks_load_from_slice_preserve_session_and_never_collide_on_item_id() {
    let loaded: Slice = serde_json::from_value(json!({
        "items": [you(1, 0, "Team check")],
        "skipped_before": 0,
        "skipped_after": 0,
        "turn": {"text": "", "state": "done"},
        "cursor": "b.1",
        "queue": [],
        "asks": [{"member": "ada", "session": "s-ada", "item": approval(1, "ada fetch")}]
    }))
    .unwrap();
    let mut c = Chat::new(
        "room-1",
        ("Ops", "Room"),
        BirdLook::new(BirdSpecies::Galah, 0),
        loaded,
    );
    assert_eq!(c.mood(), BirdMood::NeedsYou);
    c.apply(event(
        "room-ask",
        &json!({"member": "bo", "session": "s-bo", "item": approval(1, "bo run")}),
    ));
    let rows = c.rows(NOW);
    assert!(matches!(&rows[1], Row::You { text, .. } if text == "Team check"));
    let cards: Vec<(&str, &str)> = rows
        .iter()
        .filter_map(|r| match r {
            Row::Card { thread, card, .. } => Some((thread.as_str(), card.ask()?.title.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(cards, vec![("s-ada", "ada fetch"), ("s-bo", "bo run")]);
}

fn paged_chat() -> Chat {
    let loaded: Slice = serde_json::from_value(json!({
        "items": [you(51, 51, "latest")],
        "skipped_before": 50,
        "skipped_after": 0,
        "turn": {"text": "streaming", "state": "working"},
        "cursor": "b.2",
        "pending": {"text": "first queued", "random_id": "p1"},
        "queue": [],
        "waiting": approval(3, "older approval")
    }))
    .unwrap();
    Chat::new(
        "t1",
        ("Long", "Analyst"),
        BirdLook::new(BirdSpecies::Galah, 0),
        loaded,
    )
}

#[test]
fn pagination_pending_first_message_and_out_of_page_waiting_approval() {
    let mut c = paged_chat();
    assert_eq!(
        (c.has_older(), c.skipped_before(), c.oldest_id()),
        (true, 50, Some(51))
    );
    let rows = c.rows(NOW);
    assert!(
        rows.iter()
            .any(|r| matches!(r, Row::Unsent { text } if text == "first queued"))
    );
    assert!(rows.iter().any(|r| {
        matches!(r, Row::Card { card, .. } if card.ask().is_some_and(|a| a.item == 3))
    }));

    let older: Slice = serde_json::from_value(json!({
        "items": [approval(3, "older approval"), you(50, 50, "prev"), you(51, 51, "stale copy")],
        "skipped_before": 0,
        "skipped_after": 0,
        "turn": {"text": "", "state": "done"},
        "cursor": "b.1",
        "queue": []
    }))
    .unwrap();
    c.prepend_older(older);
    assert_eq!((c.has_older(), c.oldest_id()), (false, Some(3)));
    let rows = c.rows(NOW);
    assert_eq!(
        rows.iter()
            .filter(|r| matches!(r, Row::Card { .. }))
            .count(),
        1,
        "waiting approval must not render twice after paginating it in"
    );
    assert!(rows.iter().any(|r| matches!(
        r,
        Row::Agent {
            streaming: true,
            ..
        }
    )));
    c.apply(event(
        "item",
        &json!({"id": 52, "at": 52, "kind": "you", "text": "first queued", "random_id": "p1"}),
    ));
    assert!(!c.rows(NOW).iter().any(|r| matches!(r, Row::Unsent { .. })));
}

#[test]
fn live_items_advance_read_mark_and_failed_marks_retry() {
    let mut c = chat(&json!([you(1, 0, "hi")]), "done", "");
    assert_eq!(c.take_read_mark(), Some(1));
    assert_eq!(c.take_read_mark(), None);
    c.confirm_read_mark(1);
    c.apply(event("item", &you(1, 0, "hi")));
    assert_eq!(c.take_read_mark(), None);
    c.apply(event(
        "item",
        &json!({"id": 2, "at": 2, "kind": "agent", "text": "reply", "stop_reason": "end_turn"}),
    ));
    assert_eq!(c.take_read_mark(), Some(2));
    c.retry_read_mark();
    assert_eq!(c.take_read_mark(), Some(2));
    c.confirm_read_mark(2);
    assert_eq!(c.take_read_mark(), None);
}

#[test]
fn a_day_line_comes_first_and_after_an_hours_quiet() {
    let hour = 3_600_000;
    let c = chat(
        &json!([you(1, 0, "a"), you(2, hour - 1, "b"), you(3, 2 * hour, "c")]),
        "done",
        "",
    );
    let days: Vec<_> = c
        .rows(NOW)
        .iter()
        .map(|r| matches!(r, Row::Day(_)))
        .collect();
    assert_eq!(days, [true, false, false, true, false]);
}
