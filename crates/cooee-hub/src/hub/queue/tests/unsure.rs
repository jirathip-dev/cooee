use std::{path::Path, sync::Arc};

use cooee_core::{
    Item,
    shed_proto::{ErrorCode, EventKind, Method, Reported, RpcError, RunParams},
};
use serde_json::json;
use shed_client::fake::Server;

use super::super::super::tests::{ask, hub_on, scratch, seed, text};
use super::super::super::*;
use super::{queued, said, sends, stuck};

fn report(server: &Server, state: &str) {
    let state = Reported {
        state: state.to_owned(),
        ..Reported::default()
    };
    server.with(|w| w.report("cooee-t", state)).unwrap();
}

fn running(dir: &Path, state: &str) -> (Arc<Hub>, Server) {
    seed(dir, "t", "");
    let server = Server::start().unwrap();
    let run = RunParams {
        name: Some("cooee-t".to_owned()),
        acp: Some("x".to_owned()),
        ..RunParams::default()
    };
    server.with(|w| w.run(run)).unwrap();
    let hub = hub_on(dir, server.socket().parent().unwrap());
    until(|| server.seen().iter().any(|(m, _)| *m == Method::Events));
    report(&server, state);
    until(|| !turn(&hub).is_empty());
    (hub, server)
}

fn until(mut done: impl FnMut() -> bool) {
    let end = now() + 20_000;
    while !done() {
        assert!(now() < end, "never happened");
        std::thread::yield_now();
    }
}

fn turn(hub: &Hub) -> String {
    hub.thread("t").unwrap().1.state
}

fn asks(hub: &Hub) -> bool {
    let items = hub.slice("t", None, 50, 0).unwrap().items;
    items.iter().any(Item::waits)
}

fn question() -> EventKind {
    ask(String::new(), "Pay?".into(), Vec::new(), None)
}

fn took(prompt: &str) -> EventKind {
    EventKind::Turn {
        prompt: prompt.to_owned(),
        agent: Vec::new(),
    }
}

#[test]
fn a_queued_message_the_bot_took_is_sent_and_its_question_stays() {
    let dir = scratch("unsure-took");
    let (hub, server) = running(&dir, "working");
    hub.queue("t", "pay", "q1", &[], None).unwrap();
    hub.queue("t", "next", "q2", &[], None).unwrap();
    server.handle(Method::Send, |w, _| {
        w.emit("cooee-t", took("pay"));
        w.emit("cooee-t", question());
        Err(stuck())
    });
    report(&server, "done");
    until(|| asks(&hub));
    hub.watch(now() + 60_000);
    assert_eq!(
        (said(&hub), queued(&hub)),
        (vec!["pay".into()], vec!["next".into()])
    );
    assert!(asks(&hub), "the question of that turn stays");
    assert_eq!(sends(&server), 1);
}

#[test]
fn words_of_an_earlier_turn_do_not_prove_a_message_arrived() {
    let dir = scratch("unsure-busy");
    let (hub, server) = running(&dir, "running");
    assert_eq!(turn(&hub), "working", "a tool call is part of the turn");
    server.handle(Method::Send, |w, _| {
        w.emit("cooee-t", text("still on the earlier one"));
        Err(stuck())
    });
    let sent = hub.send("t", "also call Bob", "m1", &[], None);
    assert!(matches!(sent, Err(HubError::Unsure(_))), "{sent:?}");
    let again = hub.send("t", "also call Bob", "m1", &[], None);
    assert!(matches!(again, Err(HubError::Stale(_))), "{again:?}");
    server.with(|w| w.emit("cooee-t", took("also call Bob")));
    until(|| said(&hub) == ["also call Bob"]);
    hub.send("t", "also call Bob", "m1", &[], None).unwrap();
    assert_eq!(sends(&server), 1);
}

#[test]
fn a_file_that_cannot_be_sent_leaves_the_bots_question_open() {
    let dir = scratch("unsure-file");
    let (hub, server) = running(&dir, "working");
    server.with(|w| w.emit("cooee-t", question()));
    report(&server, "waiting-approval");
    until(|| turn(&hub) == "blocked");
    server.fail(Method::Upload, RpcError::new(ErrorCode::Limit, "too big"));
    let photo = Upload {
        name: "a.png".into(),
        data: b"x".to_vec(),
    };
    assert!(hub.send("t", "see this", "m1", &[photo], None).is_err());
    server.with(|w| w.emit("cooee-t", text("mark")));
    until(|| hub.thread("t").unwrap().1.text.contains("mark"));
    assert!(asks(&hub) && turn(&hub) == "blocked");
}

#[test]
fn a_summary_that_cannot_be_asked_for_leaves_the_chat_free() {
    for (n, why) in [stuck(), super::refused()].into_iter().enumerate() {
        let dir = scratch(&format!("unsure-summary-{n}"));
        let (hub, server) = running(&dir, "done");
        server.fail(Method::Send, why);
        assert!(hub.summarize("t").is_err());
        assert!(hub.send("t", "good morning", "m1", &[], None).is_err());
        hub.watch(now() + 60_000);
        server.answer(Method::Send, json!({}));
        hub.queue("t", "are you there?", "m2", &[], None).unwrap();
        until(|| said(&hub) == ["are you there?"]);
    }
}
