//! The typed SSE streams: a thread's events live and replayed after a cursor, a reset for a stale one, and the
//! home stream's `changed`.

use cooee_core::{Body, api::StreamEvent};
use serde_json::json;

use crate::threads::{chat, create, item, page, yours};

#[test]
fn a_threads_stream_sends_typed_items_and_text_as_they_happen() {
    let (cooee, shed) = chat("api-events-live");
    let id = create(&cooee, "stream it");
    item(&cooee, &id, |i| yours(i, "stream it"));
    let cursor = page(&cooee, &id).cursor;
    let mut events = cooee.events(&format!("/threads/{id}/events?since={cursor}"), "");
    shed.reply(&id, "streamed reply");
    let seen = events.until(|e| {
        matches!(&e.event, StreamEvent::Item(i) if matches!(&i.body, Body::Agent { text, .. } if text == "streamed reply"))
    });
    assert!(
        seen.iter()
            .all(|e| e.id.starts_with(cursor.split('.').next().unwrap())),
        "{seen:?}"
    );
    assert!(
        seen.iter()
            .any(|e| matches!(&e.event, StreamEvent::Text(t) if t.text == "streamed reply")),
        "{seen:?}"
    );
}

#[test]
fn a_stream_replays_after_last_event_id_and_resets_on_a_stale_cursor() {
    let (cooee, shed) = chat("api-events-replay");
    let id = create(&cooee, "replay");
    item(&cooee, &id, |i| yours(i, "replay"));
    let cursor = page(&cooee, &id).cursor;
    shed.reply(&id, "missed it");
    item(
        &cooee,
        &id,
        |i| matches!(&i.body, Body::Agent { text, .. } if text == "missed it"),
    );
    let mut events = cooee.events(
        &format!("/threads/{id}/events"),
        &format!("Last-Event-ID: {cursor}\r\n"),
    );
    events.until(
        |e| matches!(&e.event, StreamEvent::Item(i) if matches!(i.body, Body::Agent { .. })),
    );
    let mut stale = cooee.events(&format!("/threads/{id}/events?since=old-boot.1"), "");
    assert!(matches!(stale.next().event, StreamEvent::Reset(_)));
    assert!(stale.try_next().is_none(), "a reset ends the stream");
}

#[test]
fn the_home_stream_says_changed_at_once_and_when_a_row_changes() {
    let (cooee, _shed) = chat("api-events-home");
    for path in ["/events", "/home/events"] {
        let mut home = cooee.events(path, "");
        assert!(
            matches!(home.next().event, StreamEvent::Changed(_)),
            "{path}"
        );
    }
    let mut home = cooee.events("/events", "");
    home.next();
    let id = create(&cooee, "a new row");
    item(&cooee, &id, |i| yours(i, "a new row"));
    let r = cooee.send(
        "POST",
        &format!("/threads/{id}/title"),
        &[],
        &json!({ "title": "Renamed" }),
    );
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(matches!(home.next().event, StreamEvent::Changed(_)));
}
