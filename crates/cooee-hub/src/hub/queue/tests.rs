use std::fs;

use cooee_core::{
    Body,
    shed_proto::{ErrorCode, Method, RpcError},
};
use serde_json::json;

use super::super::tests::{event, followed, scratch, seed, state};
use super::super::*;

fn said(hub: &Hub) -> Vec<String> {
    let items = hub.slice("t", None, 50, 0).unwrap().items;
    let you = items.into_iter().filter_map(|i| match i.body {
        Body::You { text, .. } => Some(text),
        _ => None,
    });
    you.collect()
}

fn queued(hub: &Hub) -> Vec<String> {
    let queue = hub.thread("t").unwrap().0.queue;
    queue.into_iter().map(|q| q.text).collect()
}

fn down() -> RpcError {
    RpcError::new(ErrorCode::Internal, "down")
}

#[test]
fn a_queued_message_that_cant_be_sent_stays_first_and_goes_once_shed_takes_it() {
    let dir = scratch("queue-kept");
    seed(&dir, "t", "");
    let (hub, server) = followed("cooee-t", &dir);
    hub.apply(event("t", 1, state("working", None)));
    hub.queue("t", "first", "q1", &[], None).unwrap();
    hub.queue("t", "second", "q2", &[], None).unwrap();
    server.fail(Method::Send, down());
    hub.apply(event("t", 2, state("done", None)));
    assert_eq!(queued(&hub), ["first", "second"]);
    assert_eq!(said(&hub), [""; 0]);
    let told = server
        .seen()
        .into_iter()
        .rfind(|(m, _)| *m == Method::State);
    assert_eq!(
        told.unwrap().1["state"],
        "done",
        "the agent isn't left working"
    );
    let kept = fs::read_to_string(dir.join("data/threads/t.json")).unwrap();
    assert!(kept.contains("\"first\""), "{kept}");

    server.answer(Method::Send, json!({}));
    hub.watch(now());
    assert_eq!(said(&hub), ["first"]);
    assert_eq!(queued(&hub), ["second"]);
}

#[test]
fn a_new_message_that_cant_be_sent_is_the_senders_again_and_an_older_one_keeps_its_place() {
    let dir = scratch("queue-own");
    seed(&dir, "t", "");
    let (hub, server) = followed("cooee-t", &dir);
    server.fail(Method::Send, down());
    assert!(hub.queue("t", "mine", "q1", &[], None).is_err());
    assert_eq!(queued(&hub), [""; 0]);

    hub.apply(event("t", 1, state("working", None)));
    hub.queue("t", "older", "q2", &[], None).unwrap();
    hub.apply(event("t", 2, state("done", None)));
    let after = hub.queue("t", "newer", "q3", &[], None).unwrap();
    let after: Vec<&str> = after.iter().map(|q| q.text.as_str()).collect();
    assert_eq!(after, ["older", "newer"]);
}

#[test]
fn a_message_sent_into_the_turn_stays_queued_when_it_cant_be() {
    let dir = scratch("queue-steer");
    seed(&dir, "t", "");
    let (hub, server) = followed("cooee-t", &dir);
    hub.apply(event("t", 1, state("working", None)));
    hub.queue("t", "now", "q1", &[], None).unwrap();
    server.fail(Method::Send, down());
    assert!(hub.unqueue("t", "q1", true).is_err());
    assert_eq!(queued(&hub), ["now"]);
    server.answer(Method::Send, json!({}));
    assert_eq!(hub.unqueue("t", "q1", true).unwrap(), []);
    assert_eq!(said(&hub), ["now"]);
}
