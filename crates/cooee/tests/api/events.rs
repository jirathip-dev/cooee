use cooee_core::{
    Body,
    api::{DeviceRow, Said, StreamEvent},
};
use serde_json::json;

use crate::{
    support::Cooee,
    threads::{chat, create, item, page, yours},
};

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

fn streaming_then_removed(name: &str, remove: impl FnOnce(&Cooee, &str)) {
    let (cooee, shed) = chat(name);
    let id = create(&cooee, "revoke");
    item(&cooee, &id, |i| yours(i, "revoke"));
    let mut other = cooee.stranger();
    other.cookie = format!("cooee={}", other.pair().expect("pair second device"));
    let path = format!("/threads/{id}/events?since={}", page(&cooee, &id).cursor);
    let mut thread = other.events(&path, "");
    let mut home = other.events("/events", "");
    let mut kept = cooee.events(&path, "");
    let says = |said: &'static str| move |e: &crate::support::Sse| matches!(&e.event, StreamEvent::Item(i) if matches!(&i.body, Body::Agent { text, .. } if text == said));
    shed.reply(&id, "before");
    thread.until(says("before"));
    home.next();

    let devices: Vec<DeviceRow> = cooee.typed("/devices");
    let removed = devices.into_iter().find(|d| !d.me).expect("other").id;
    remove(&cooee, &removed);
    let rev = |cursor: &str| cursor.rsplit_once('.').unwrap().1.parse::<u64>().unwrap();
    let last = rev(&page(&cooee, &id).cursor);
    shed.reply(&id, "after removal");

    kept.until(says("after removal"));
    while let Some(e) = thread.try_next() {
        assert!(rev(&e.id) <= last, "sent after removal: {e:?}");
    }
    while home.try_next().is_some() {}
    assert_eq!(other.get("/events").status, 401);
}

#[test]
fn removing_a_device_ends_its_open_thread_and_home_streams() {
    streaming_then_removed("api-events-revoke", |cooee, id| {
        let _: Said = cooee.post("/devices/remove", &json!({ "id": id }));
    });
}

#[test]
fn removing_a_device_with_the_cli_ends_its_open_thread_and_home_streams() {
    streaming_then_removed("api-events-revoke-cli", |cooee, id| {
        cooee.cli(&["devices", "rm", id]);
    });
}
