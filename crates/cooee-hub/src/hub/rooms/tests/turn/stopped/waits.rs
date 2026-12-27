use std::sync::Arc;

use cooee_core::shed_proto::{ErrorCode, Method, RpcError};
use serde_json::json;
use shed_client::fake::Server;

use super::super::super::super::super::{
    Hub, lock, now,
    rooms::Giving,
    send::PROOF_WAIT,
    tests::{scratch, until},
};
use super::owned::{began, emit, last_prompt, reply, told};
use super::{ada, member, prompts, says, seated, waiting};

fn stuck(server: &Server) {
    server.fail(Method::Send, RpcError::new(ErrorCode::Internal, "stuck"));
}

fn stopped_unconfirmed(name: &str) -> (Arc<Hub>, Server, u64) {
    let dir = scratch(name);
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    stuck(&server);
    hub.take_turn("room").unwrap();
    let sent = now();
    server.answer(Method::Send, json!({}));
    hub.cancel("room").unwrap();
    until(|| now() > sent);
    stuck(&server);
    (hub, server, sent + PROOF_WAIT)
}

fn still_waits(hub: &Hub) {
    assert_eq!((ada(hub).heard, ada(hub).session.as_str()), (2, "s1"));
    assert_eq!(waiting(hub), 1);
    assert!(!hub.thread("s1").unwrap().0.closed);
    assert!(!told(hub).contains("couldn’t reply"));
}

#[test]
fn a_stopped_turns_wait_that_ends_leaves_a_newer_unconfirmed_one_to_its_answer() {
    let (hub, server, first_due) = stopped_unconfirmed("room-waits-answer");
    says(&hub, "and a car");
    until(|| ada(&hub).heard == 2);
    hub.watch(first_due);
    still_waits(&hub);
    emit(&server, began(&last_prompt(&server)));
    emit(&server, reply("New answer"));
    until(|| told(&hub).contains("New answer"));
    hub.watch(now() + 2 * PROOF_WAIT);
    assert_eq!((ada(&hub).heard, ada(&hub).session.as_str()), (2, "s1"));
    assert_eq!(prompts(&server).len(), 2);
}

#[test]
fn a_newer_unconfirmed_turn_fails_once_its_own_wait_ends_and_nothing_is_lost() {
    let (hub, server, first_due) = stopped_unconfirmed("room-waits-both");
    says(&hub, "and a car");
    until(|| ada(&hub).heard == 2);
    hub.watch(first_due);
    still_waits(&hub);
    hub.watch(now() + 2 * PROOF_WAIT);
    assert_eq!((ada(&hub).heard, ada(&hub).session.as_str()), (0, ""));
    assert_eq!(waiting(&hub), 0);
    assert!(hub.thread("s1").unwrap().0.closed);
    assert_eq!(told(&hub).matches("couldn’t reply").count(), 1);
    server.answer(Method::Send, json!({}));
    says(&hub, "and a train");
    until(|| !ada(&hub).session.is_empty());
    let given = last_prompt(&server);
    for text in ["red hotel", "and a car", "and a train"] {
        assert!(given.contains(text), "{given}");
    }
}

#[test]
fn a_wait_that_ends_while_the_next_turn_is_given_leaves_that_one_to_its_answer() {
    let (hub, server, first_due) = stopped_unconfirmed("room-waits-giving");
    says(&hub, "and a car");
    until(|| ada(&hub).heard == 2);
    let room = hub.live("room").unwrap();
    lock(&room).giving = Some(Giving::default());
    hub.watch(first_due);
    hub.started("room", ("ada", 2), Ok("s1".to_owned()))
        .unwrap();
    still_waits(&hub);
    emit(&server, began(&last_prompt(&server)));
    emit(&server, reply("New answer"));
    until(|| told(&hub).contains("New answer"));
}
