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

fn refused() -> RpcError {
    RpcError::new(ErrorCode::NoLink, "not now")
}

fn sends(server: &shed_client::fake::Server) -> usize {
    let seen = server.seen();
    seen.iter().filter(|(m, _)| *m == Method::Send).count()
}

#[test]
fn a_queued_message_that_cant_be_sent_stays_first_and_goes_once_shed_takes_it() {
    let dir = scratch("queue-kept");
    seed(&dir, "t", "");
    let (hub, server) = followed("cooee-t", &dir);
    hub.apply(event("t", 1, state("working", None)));
    hub.queue("t", "first", "q1", &[], None).unwrap();
    hub.queue("t", "second", "q2", &[], None).unwrap();
    server.fail(Method::Send, refused());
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

    hub.apply(event("t", 3, state("done", None)));
    hub.watch(now());
    assert_eq!(sends(&server), 1, "it waits before it goes again");
    hub.watch(now() + 31_000);
    hub.watch(now() + 45_000);
    assert_eq!(sends(&server), 2, "and longer each time");
    server.answer(Method::Send, json!({}));
    hub.watch(now() + 5 * 60_000);
    assert_eq!(said(&hub), ["first"]);
    assert_eq!(queued(&hub), ["second"]);
}

#[test]
fn a_new_message_that_cant_be_sent_is_the_senders_again_and_an_older_one_keeps_its_place() {
    let dir = scratch("queue-own");
    seed(&dir, "t", "");
    let (hub, server) = followed("cooee-t", &dir);
    server.fail(Method::Send, refused());
    assert!(hub.queue("t", "mine", "q1", &[], None).is_err());
    assert_eq!(queued(&hub), [""; 0]);
    assert_eq!(sends(&server), 1);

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
    server.fail(Method::Send, refused());
    assert!(hub.unqueue("t", "q1", true).is_err());
    assert_eq!(queued(&hub), ["now"]);
    server.answer(Method::Send, json!({}));
    assert_eq!(hub.unqueue("t", "q1", true).unwrap(), []);
    assert_eq!(said(&hub), ["now"]);
}

#[test]
fn a_queued_message_that_may_have_arrived_goes_again_only_when_the_owner_says_so() {
    let dir = scratch("queue-unsure");
    seed(&dir, "t", "");
    let (hub, server) = followed("cooee-t", &dir);
    hub.apply(event("t", 1, state("working", None)));
    hub.queue("t", "pay the invoice", "q1", &[], None).unwrap();
    server.fail(Method::Send, RpcError::new(ErrorCode::Internal, "stuck"));
    hub.apply(event("t", 2, state("done", None)));
    server.answer(Method::Send, json!({}));
    hub.apply(event("t", 3, state("done", None)));
    hub.watch(now() + 60 * 60_000);
    assert_eq!(sends(&server), 1);
    assert_eq!(queued(&hub), ["pay the invoice"]);
    let items = hub.slice("t", None, 50, 0).unwrap().items;
    let Body::Note { text } = &items.last().unwrap().body else {
        panic!("{items:?}");
    };
    assert!(
        text.contains("“pay the invoice” may not have reached"),
        "{text}"
    );
    assert_eq!(hub.unqueue("t", "q1", true).unwrap(), []);
    assert_eq!(said(&hub), ["pay the invoice"]);
}

#[test]
fn a_queued_message_sent_again_under_its_id_reaches_the_agent_once() {
    let dir = scratch("queue-resent");
    seed(&dir, "t", "");
    let (hub, server) = followed("cooee-t", &dir);
    hub.apply(event("t", 1, state("working", None)));
    hub.queue("t", "book it", "q1", &[], None).unwrap();
    server.answer(Method::Send, json!({}));
    for _ in 0..2 {
        hub.send("t", "book it", "q1", &[], None).unwrap();
        hub.queue("t", "book it", "q1", &[], None).unwrap();
    }
    hub.apply(event("t", 2, state("done", None)));
    assert_eq!((said(&hub), queued(&hub)), (vec!["book it".into()], vec![]));
    assert_eq!(sends(&server), 1);
}
