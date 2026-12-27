use std::thread;

use cooee_core::shed_proto::{ErrorCode, EventKind, Method, RpcError};
use serde_json::json;

use super::super::super::super::super::{
    lock, now,
    rooms::Giving,
    tests::{event, scratch, state, until},
};
use super::{ada, answers, calls, exited, member, prompts, says, seated, waiting};

#[test]
fn a_replaced_agents_late_words_leave_its_replacements_turn_alone() {
    let (hub, server) = exited("room-late-words");
    hub.take_turn("room").unwrap();
    let new = ada(&hub);
    hub.apply(event("s1", 1_000, state("working", None)));
    hub.apply(event("s1", 1_001, state("error", Some("late"))));
    assert_eq!(waiting(&hub), 1);
    let reply = EventKind::Reply {
        text: "An old answer".to_owned(),
        stop_reason: "end_turn".to_owned(),
    };
    hub.apply(event("s1", 1_002, reply));
    assert_eq!(waiting(&hub), 1);
    assert_eq!(ada(&hub), new);
    answers(&hub, &server);
    let room = format!("{:?}", hub.slice("room", None, 50, 0).unwrap().items);
    assert!(room.contains("Booked"), "{room}");
    assert!(
        !room.contains("couldn’t reply") && !room.contains("An old answer"),
        "{room}"
    );
}

#[test]
fn an_exit_while_a_message_goes_out_leaves_the_turn_to_the_new_agent() {
    let dir = scratch("room-late-exit");
    let you = json!({ "id": 1, "at": 1, "kind": "you", "text": "go", "random_id": "r0" });
    member(&dir, &[you]);
    let (hub, server) = seated(&dir);
    server.handle(Method::Send, |_, p| {
        if p["name"] == "cooee-s1" {
            return Err(RpcError::new(ErrorCode::InvalidParams, "it stopped"));
        }
        Ok(json!({}))
    });
    server.hold(Method::Send, Some("cooee-s1"));
    thread::scope(|s| {
        let turn = s.spawn(|| hub.take_turn("room"));
        until(|| calls(&server, Method::Send).len() == 1);
        server.with(|w| w.exit("cooee-s1", 1)).unwrap();
        until(|| !lock(&hub.live("s1").unwrap()).held.is_empty());
        server.release(Method::Send, Some("cooee-s1"));
        turn.join().unwrap().unwrap();
    });
    assert_ne!(ada(&hub).session, "s1");
    assert_eq!((prompts(&server).len(), waiting(&hub)), (2, 1));
    answers(&hub, &server);
    let room = format!("{:?}", hub.slice("room", None, 50, 0).unwrap().items);
    assert!(
        room.contains("Booked") && !room.contains("couldn’t reply"),
        "{room}"
    );
}

#[test]
fn a_new_agent_given_up_while_the_old_one_closes_loses_its_seat() {
    let (hub, server) = exited("room-late-close");
    server.fail(Method::Send, RpcError::new(ErrorCode::Internal, "stuck"));
    server.hold(Method::Kill, Some("cooee-s1"));
    let new = thread::scope(|s| {
        let turn = s.spawn(|| hub.take_turn("room"));
        until(|| calls(&server, Method::Kill).len() == 1);
        let new = ada(&hub).session;
        hub.watch(now() + 6_000);
        server.release(Method::Kill, Some("cooee-s1"));
        turn.join().unwrap().unwrap();
        new
    });
    assert!(!new.is_empty() && new != "s1", "{new}");
    assert_eq!((ada(&hub).heard, ada(&hub).session.as_str()), (0, ""));
    assert_eq!(waiting(&hub), 0);
    assert!(hub.thread(&new).unwrap().0.closed);
    assert!(hub.thread("s1").unwrap().0.closed);
}

#[test]
fn a_message_in_doubt_before_its_agent_is_seated_is_given_up_once_it_is() {
    let dir = scratch("room-late-doubt");
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    server.fail(Method::Send, RpcError::new(ErrorCode::Internal, "stuck"));
    hub.take_turn("room").unwrap();
    let room = hub.live("room").unwrap();
    lock(&room).giving = Some(Giving::default());
    hub.watch(now() + 6_000);
    assert_eq!((ada(&hub).heard, ada(&hub).session.as_str()), (1, "s1"));
    assert_eq!(waiting(&hub), 1);
    hub.started("room", ("ada", 1), Ok("s1".to_owned()))
        .unwrap();
    assert_eq!((ada(&hub).heard, ada(&hub).session.as_str()), (0, ""));
    assert_eq!(waiting(&hub), 0);
}

#[test]
fn a_failure_before_a_turn_is_given_leaves_it_to_a_new_agent() {
    let dir = scratch("room-late-before");
    let you = json!({ "id": 1, "at": 1, "kind": "you", "text": "go", "random_id": "r0" });
    member(&dir, &[you]);
    let (hub, server) = seated(&dir);
    lock(&hub.live("room").unwrap()).waiting = true;
    server.with(|w| w.exit("cooee-s1", 1)).unwrap();
    until(|| hub.thread("s1").unwrap().1.state == "ended");
    assert_eq!(waiting(&hub), 1);
    hub.take_turn("room").unwrap();
    assert_ne!(ada(&hub).session, "s1");
    answers(&hub, &server);
    says(&hub, "and a car");
    until(|| ada(&hub).heard > 1);
}
