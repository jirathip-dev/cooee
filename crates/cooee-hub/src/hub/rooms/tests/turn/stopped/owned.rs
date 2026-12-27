use std::{sync::Arc, thread};

use cooee_core::shed_proto::{ErrorCode, EventKind, Method, RpcError};
use serde_json::json;
use shed_client::fake::Server;

use super::super::super::super::super::{
    Hub, lock, now,
    tests::{event, scratch, state, until},
};
use super::super::hub_ask;
use super::{ada, answers, calls, exited, member, prompts, says, seated, waiting};

pub(super) fn reply(text: &str) -> EventKind {
    EventKind::Reply {
        text: text.to_owned(),
        stop_reason: "end_turn".to_owned(),
    }
}

pub(super) fn began(prompt: &str) -> EventKind {
    EventKind::Turn {
        prompt: prompt.to_owned(),
        agent: Vec::new(),
    }
}

pub(super) fn emit(server: &Server, kind: EventKind) {
    server.with(|w| w.emit("cooee-s1", kind));
}

pub(super) fn told(hub: &Hub) -> String {
    format!("{:?}", hub.slice("room", None, 50, 0).unwrap().items)
}

pub(super) fn stopped_turn(name: &str) -> (Arc<Hub>, Server) {
    let dir = scratch(name);
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    hub.take_turn("room").unwrap();
    hub.cancel("room").unwrap();
    (hub, server)
}

fn unconfirmed(name: &str) -> (Arc<Hub>, Server) {
    let dir = scratch(name);
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    server.fail(Method::Send, RpcError::new(ErrorCode::Internal, "stuck"));
    hub.take_turn("room").unwrap();
    server.answer(Method::Send, json!({}));
    hub.cancel("room").unwrap();
    server.with(|w| w.exit("cooee-s1", 1)).unwrap();
    until(|| hub.thread("s1").unwrap().1.state == "ended");
    (hub, server)
}

pub(super) fn last_prompt(server: &Server) -> String {
    prompts(server).last().unwrap().1.clone()
}

#[test]
fn a_bot_taken_out_while_its_new_agent_starts_is_given_nothing() {
    let (hub, server) = exited("room-owned-out");
    server.hold(Method::Run, None);
    thread::scope(|s| {
        let turn = s.spawn(|| hub.take_turn("room"));
        until(|| calls(&server, Method::Run).len() == 1);
        hub.member("room", "ada", true, None).unwrap();
        server.release(Method::Run, None);
        turn.join().unwrap().unwrap();
    });
    assert_eq!(prompts(&server), []);
    assert!(server.with(|w| w.terminals.values().all(|t| t.exit.is_some())));
}

#[test]
fn a_bot_taken_out_before_its_message_goes_out_is_given_nothing() {
    let dir = scratch("room-owned-out-running");
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    server.hold(Method::State, Some("cooee-s1"));
    thread::scope(|s| {
        let turn = s.spawn(|| hub.take_turn("room"));
        until(|| !calls(&server, Method::State).is_empty());
        hub.member("room", "ada", true, None).unwrap();
        server.release(Method::State, Some("cooee-s1"));
        turn.join().unwrap().unwrap();
    });
    assert_eq!(prompts(&server), []);
    assert_eq!(calls(&server, Method::Run).len(), 0);
}

#[test]
fn a_bot_added_back_while_its_old_turn_starts_gets_only_its_new_one() {
    let (hub, server) = exited("room-owned-back");
    server.hold(Method::Run, None);
    thread::scope(|s| {
        let turn = s.spawn(|| hub.take_turn("room"));
        until(|| calls(&server, Method::Run).len() == 1);
        hub.member("room", "ada", true, None).unwrap();
        let live = hub.live("room").unwrap();
        lock(&live).meta.members.push(cooee_core::Member {
            persona: "ada".to_owned(),
            ..cooee_core::Member::default()
        });
        let again = cooee_core::RoomTurn::new("ada".into(), cooee_core::Reason::Mention);
        lock(&live).meta.round.push(again);
        server.release(Method::Run, None);
        turn.join().unwrap().unwrap();
    });
    assert_eq!(prompts(&server), []);
    let room = hub.thread("room").unwrap().0;
    let ada = room.members.iter().find(|m| m.persona == "ada").unwrap();
    assert_eq!(
        (ada.session.as_str(), ada.heard, room.round.len()),
        ("", 0, 1)
    );
}

#[test]
fn an_unconfirmed_message_is_given_to_the_new_agent_whenever_its_wait_ends() {
    for when in ["before", "during", "after"] {
        let (hub, server) = unconfirmed(&format!("room-owned-unsure-{when}"));
        let late = || hub.watch(now() + 6_000);
        server.hold(Method::Get, Some("cooee-s1"));
        server.hold(Method::Run, None);
        let asked = calls(&server, Method::Get).len();
        says(&hub, "and a car");
        until(|| calls(&server, Method::Get).len() > asked);
        if when == "before" {
            late();
        }
        server.release(Method::Get, Some("cooee-s1"));
        until(|| calls(&server, Method::Run).len() == 1);
        if when == "during" {
            late();
        }
        server.release(Method::Run, None);
        until(|| ada(&hub).heard > 1 && ada(&hub).session != "s1");
        if when == "after" {
            late();
        }
        let given = last_prompt(&server);
        assert!(
            given.contains("red hotel") && given.contains("and a car"),
            "{when}: {given}"
        );
        assert_eq!(waiting(&hub), 1, "{when}");
        answers(&hub, &server);
        says(&hub, "and a train");
        until(|| last_prompt(&server).contains("and a train"));
        let next = last_prompt(&server);
        assert!(!next.contains("red hotel"), "{when}: {next}");
    }
}

#[test]
fn an_unconfirmed_message_outlives_a_new_agent_that_doesnt_start() {
    let (hub, server) = unconfirmed("room-owned-unsure-fails");
    server.fail(Method::Run, RpcError::new(ErrorCode::Internal, "no room"));
    says(&hub, "and a car");
    until(|| waiting(&hub) == 0);
    assert_eq!(ada(&hub).heard, 0);
    server.handle(Method::Run, super::runs);
    says(&hub, "and a train");
    until(|| ada(&hub).heard > 1);
    let given = last_prompt(&server);
    for text in ["red hotel", "and a car", "and a train"] {
        assert!(given.contains(text), "{given}");
    }
}

#[test]
fn a_message_proven_taken_before_the_agent_stopped_is_not_given_again() {
    let dir = scratch("room-owned-proven");
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    server.fail(Method::Send, RpcError::new(ErrorCode::Internal, "stuck"));
    hub.take_turn("room").unwrap();
    server.answer(Method::Send, json!({}));
    emit(&server, began("[Owner]: book the red hotel"));
    server.with(|w| w.exit("cooee-s1", 1)).unwrap();
    until(|| waiting(&hub) == 0);
    says(&hub, "and a car");
    until(|| ada(&hub).heard > 1);
    let given = last_prompt(&server);
    assert!(
        given.contains("and a car") && !given.contains("red hotel"),
        "{given}"
    );
}

#[test]
fn a_stopped_turns_reply_while_the_next_message_goes_out_is_not_its_answer() {
    let (hub, server) = stopped_turn("room-owned-late");
    server.hold(Method::Send, Some("cooee-s1"));
    says(&hub, "and a car");
    until(|| prompts(&server).len() == 2);
    emit(&server, reply("An old answer"));
    until(|| !lock(&hub.live("s1").unwrap()).held.is_empty());
    server.release(Method::Send, Some("cooee-s1"));
    until(|| ada(&hub).heard == 2);
    until(|| {
        let own = hub.slice("s1", None, 50, 0).unwrap().items;
        format!("{own:?}").contains("An old answer")
    });
    assert_eq!(waiting(&hub), 1);
    answers(&hub, &server);
    let room = told(&hub);
    assert!(
        room.contains("Booked") && !room.contains("An old answer"),
        "{room}"
    );
}

#[test]
fn a_stopped_turns_reply_after_the_next_one_was_taken_is_not_its_answer() {
    let (hub, server) = stopped_turn("room-owned-taken");
    let first = prompts(&server).remove(0).1;
    emit(&server, began(&first));
    says(&hub, "and a car");
    until(|| ada(&hub).heard == 2);
    emit(&server, began(&last_prompt(&server)));
    emit(&server, reply("An old answer"));
    emit(&server, state("working", None));
    emit(&server, reply("A new answer"));
    until(|| waiting(&hub) == 0);
    let room = told(&hub);
    assert!(
        room.contains("A new answer") && !room.contains("An old answer"),
        "{room}"
    );
}

#[test]
fn a_stopped_turns_failure_leaves_the_next_turn_alone_and_its_own_ends_it() {
    let (hub, server) = stopped_turn("room-owned-failure");
    let first = prompts(&server).remove(0).1;
    emit(&server, began(&first));
    says(&hub, "and a car");
    until(|| ada(&hub).heard == 2);
    emit(&server, reply(""));
    emit(&server, state("error", Some("signed out")));
    until(|| hub.thread("s1").unwrap().1.state == "error");
    assert_eq!(waiting(&hub), 1);
    assert!(!told(&hub).contains("couldn’t reply"));
    emit(&server, began(&last_prompt(&server)));
    emit(&server, state("working", None));
    emit(&server, state("error", Some("signed out again")));
    until(|| waiting(&hub) == 0);
    assert!(told(&hub).contains("Signed out again."));
}

#[test]
fn a_question_of_an_agent_that_isnt_starting_doesnt_block_the_group() {
    let (hub, server) = exited("room-owned-ask");
    hub.take_turn("room").unwrap();
    let new = ada(&hub).session;
    let terminal = hub.thread(&new).unwrap().0.terminal;
    answers(&hub, &server);
    server.with(|w| w.exit(&terminal, 1)).unwrap();
    until(|| hub.thread(&new).unwrap().1.state == "ended");
    server.hold(Method::Run, None);
    says(&hub, "and a car");
    until(|| calls(&server, Method::Run).len() == 2);
    let (_, mut rx) = hub.subscribe("room", "").unwrap();
    hub.apply(event("s1", 1_000, hub_ask()));
    hub.apply(event(&new, 1_000, hub_ask()));
    let asks = || hub.slice("room", None, 50, 0).unwrap().asks.len();
    assert_eq!(asks(), 0);
    let sent = std::iter::from_fn(|| rx.try_recv().ok());
    let sent: Vec<_> = sent.map(|o| o.event.name()).collect();
    assert!(!sent.contains(&"room-ask"), "{sent:?}");
    server.release(Method::Run, None);
    until(|| ada(&hub).session != new);
    assert_eq!(asks(), 0);
    let next = ada(&hub).session;
    hub.apply(event(&next, 1_000, hub_ask()));
    assert_eq!(asks(), 1, "the seated agent's question still shows");
}

#[test]
fn a_stopped_turns_question_doesnt_block_the_next_turn_on_the_same_agent() {
    let (hub, server) = stopped_turn("room-owned-ask-turn");
    let first = prompts(&server).remove(0).1;
    emit(&server, began(&first));
    says(&hub, "and a car");
    until(|| ada(&hub).heard == 2);
    let blocked = || hub.thread("s1").unwrap().1.state;
    emit(&server, hub_ask());
    emit(&server, state("waiting-approval", None));
    until(|| blocked() == "blocked");
    let asks = || hub.slice("room", None, 50, 0).unwrap().asks.len();
    assert_eq!(asks(), 0);
    emit(&server, reply("An old answer"));
    emit(&server, began(&last_prompt(&server)));
    emit(&server, hub_ask());
    until(|| asks() == 1);
    assert_eq!(waiting(&hub), 1);
}
