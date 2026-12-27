use std::{path::Path, sync::Arc};

use cooee_core::{
    api::StreamEvent,
    shed_proto::{ErrorCode, EventKind, Method, Reported, RpcError},
};
use serde_json::json;
use shed_client::fake::Server;

use super::super::super::super::super::{
    Hub,
    tests::{hub_on, scratch, state, until},
};
use super::super::hub_ask;
use super::owned::{began, emit, last_prompt, reply, stopped_turn, told};
use super::{ada, member, prompts, says, seated, waiting};

const HOTEL: &str = "book the red hotel";

fn asks(hub: &Hub) -> usize {
    hub.slice("room", None, 50, 0).unwrap().asks.len()
}

fn retried(name: &str, confirmed: bool) -> (Arc<Hub>, Server) {
    let dir = scratch(name);
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    let stuck = || server.fail(Method::Send, RpcError::new(ErrorCode::Internal, "stuck"));
    stuck();
    hub.take_turn("room").unwrap();
    server.answer(Method::Send, json!({}));
    hub.cancel("room").unwrap();
    if !confirmed {
        stuck();
    }
    hub.send("room", HOTEL, "again", &[], None).unwrap();
    until(|| ada(&hub).heard == 2);
    let given = prompts(&server);
    assert_eq!(given[0], given[1]);
    (hub, server)
}

fn cancelled() -> EventKind {
    EventKind::Reply {
        text: String::new(),
        stop_reason: "cancelled".to_owned(),
    }
}

fn reopened(dir: &Path, hub: Arc<Hub>, server: &Server) -> Arc<Hub> {
    hub.store.flush();
    drop(hub);
    hub_on(dir, server)
}

#[test]
fn a_message_sent_again_after_an_unconfirmed_one_gets_its_answer() {
    for confirmed in [true, false] {
        let (hub, server) = retried(&format!("room-told-again-{confirmed}"), confirmed);
        emit(&server, began(&last_prompt(&server)));
        emit(&server, state("working", None));
        emit(&server, reply("Fresh answer"));
        until(|| told(&hub).contains("Fresh answer"));
        assert_eq!(hub.thread("room").unwrap().0.round[0].member, "bo");
    }
}

#[test]
fn a_message_sent_again_is_answered_after_the_first_ones_cancelled_turn() {
    for confirmed in [true, false] {
        let (hub, server) = retried(&format!("room-told-cancelled-{confirmed}"), confirmed);
        let prompt = last_prompt(&server);
        emit(&server, began(&prompt));
        emit(&server, cancelled());
        emit(&server, state("done", None));
        emit(&server, began(&prompt));
        emit(&server, state("working", None));
        emit(&server, reply("Fresh answer"));
        until(|| told(&hub).contains("Fresh answer"));
    }
}

#[test]
fn a_message_sent_again_that_fails_before_it_begins_ends_its_turn() {
    let (hub, server) = retried("room-told-fails", true);
    emit(&server, state("error", Some("signed out")));
    until(|| told(&hub).contains("Signed out."));
}

#[test]
fn a_stopped_turns_late_question_alerts_nobody() {
    let (hub, server) = stopped_turn("room-told-alert");
    let mut mac = hub.listen("desk", None);
    emit(&server, began(&last_prompt(&server)));
    emit(&server, hub_ask());
    until(|| {
        let own = hub.slice("s1", None, 50, 0).unwrap().items;
        own.iter().any(cooee_core::Item::waits)
    });
    assert_eq!(asks(&hub), 0);
    let mut alerts = || {
        let sent = std::iter::from_fn(|| mac.rx.try_recv().ok());
        let alerts = sent.filter(|t| matches!(t.event, StreamEvent::Alert(_)));
        alerts.count()
    };
    assert_eq!(alerts(), 0);
    emit(&server, reply("An old answer"));
    says(&hub, "and a car");
    until(|| ada(&hub).heard == 2);
    emit(&server, began(&last_prompt(&server)));
    emit(&server, hub_ask());
    until(|| asks(&hub) == 1);
    until(|| alerts() == 1);
}

#[test]
fn a_restart_keeps_a_stopped_turns_question_and_answer_out_of_the_next_turn() {
    let dir = scratch("room-told-restart");
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    hub.take_turn("room").unwrap();
    emit(&server, began(&last_prompt(&server)));
    hub.cancel("room").unwrap();
    says(&hub, "and a car");
    until(|| ada(&hub).heard == 2);
    emit(&server, hub_ask());
    emit(&server, state("waiting-approval", None));
    until(|| hub.thread("s1").unwrap().1.state == "blocked");
    assert_eq!(asks(&hub), 0);
    let waits = Reported {
        state: "waiting-approval".to_owned(),
        ..Reported::default()
    };
    server.with(|w| w.terminal("cooee-s1").unwrap().reported = Some(waits));

    let hub = reopened(&dir, hub, &server);
    assert_eq!(asks(&hub), 0);
    let state = hub.slice("room", None, 50, 0).unwrap().turn.state;
    assert_eq!(state, "working");
    emit(&server, reply("An old answer"));
    emit(&server, began(&last_prompt(&server)));
    emit(&server, hub_ask());
    until(|| asks(&hub) == 1);
    assert_eq!(waiting(&hub), 1);
    assert!(!told(&hub).contains("An old answer"));

    let hub = reopened(&dir, hub, &server);
    assert_eq!(asks(&hub), 1, "the turn's own question still blocks it");
    emit(&server, reply("A new answer"));
    until(|| waiting(&hub) == 0);
    assert!(told(&hub).contains("A new answer"));
}

#[test]
fn a_restart_counts_each_turn_of_a_bot_once() {
    let dir = scratch("room-told-once");
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    hub.take_turn("room").unwrap();
    emit(&server, began(&last_prompt(&server)));
    hub.cancel("room").unwrap();
    emit(&server, state("error", Some("signed out")));
    until(|| hub.thread("s1").unwrap().1.state == "error");
    says(&hub, "and a car");
    until(|| ada(&hub).heard == 2);
    let stopped = last_prompt(&server);
    hub.cancel("room").unwrap();
    says(&hub, "and a train");
    until(|| ada(&hub).heard == 3);

    let hub = reopened(&dir, hub, &server);
    emit(&server, began(&stopped));
    emit(&server, reply("An old answer"));
    emit(&server, began(&last_prompt(&server)));
    emit(&server, reply("A new answer"));
    until(|| waiting(&hub) == 0);
    let room = told(&hub);
    assert!(
        room.contains("A new answer") && !room.contains("An old answer"),
        "{room}"
    );
}
