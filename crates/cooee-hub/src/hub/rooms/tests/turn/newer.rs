use super::*;

pub(super) fn newer(id: u64, at: u64) -> Value {
    let mut newer = ask(id, at);
    newer["waits"] = json!(true);
    newer["card"] = json!({ "kind": "retina", "item": id, "waits": true });
    newer
}

pub(super) fn kind(id: u64, at: u64) -> Value {
    json!({ "id": id, "at": at, "seq": id, "kind": "retina", "waits": true })
}

#[test]
fn a_newer_question_blocks_its_group_until_its_turn_ends() {
    let dir = scratch("room-newer-ends");
    group(&dir, &[]);
    let you = json!({ "id": 1, "at": 1, "kind": "you", "text": "go", "random_id": "r" });
    member(&dir, &[you, newer(2, now())]);
    let hub = hub(&dir);
    let (_, mut rx) = hub.subscribe("room", "").unwrap();
    assert!(blocked(&hub));
    hub.apply(event("s1", 3, state("working", None)));
    hub.apply(event("s1", 4, state("done", None)));
    assert!(!blocked(&hub));
    let told = std::iter::from_fn(|| rx.try_recv().ok());
    let asks = told.filter_map(|o| match o.event {
        cooee_core::api::StreamEvent::RoomAsk(a) => Some(a.item.open()),
        _ => None,
    });
    assert_eq!(asks.collect::<Vec<_>>(), [false]);
}
