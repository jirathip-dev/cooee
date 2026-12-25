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
    running_with(dir, state, "")
}

fn running_with(dir: &Path, state: &str, lines: &str) -> (Arc<Hub>, Server) {
    seed(dir, "t", lines);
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

fn photo(name: &str) -> Upload {
    Upload {
        name: name.into(),
        data: name.as_bytes().to_vec(),
    }
}

#[test]
fn a_photo_that_arrives_proves_nothing_about_an_earlier_one() {
    let dir = scratch("unsure-photos");
    let (hub, server) = running(&dir, "working");
    server.answer(Method::Upload, json!({ "handle": "h", "size": 1 }));
    hub.queue("t", "", "p1", &[photo("one.png")], None).unwrap();
    server.fail(Method::Send, stuck());
    report(&server, "done");
    until(|| lock(&hub.live("t").unwrap()).unproven());
    hub.watch(now() + 60_000);
    server.handle(Method::Send, |w, _| {
        w.emit("cooee-t", took(""));
        Ok(json!({}))
    });
    hub.send("t", "", "p2", &[photo("two.png")], None).unwrap();
    server.with(|w| w.emit("cooee-t", text("mark")));
    until(|| hub.thread("t").unwrap().1.text.contains("mark"));
    assert_eq!(hub.thread("t").unwrap().0.queue.len(), 1);
}

#[test]
fn a_send_that_fails_as_the_link_drops_leaves_the_chat_free() {
    let dir = scratch("unsure-link");
    let (hub, server) = running(&dir, "done");
    server.handle(Method::Send, |w, _| {
        w.close_streams();
        Err(stuck())
    });
    assert!(hub.send("t", "hello", "m1", &[], None).is_err());
    let streams = || {
        let seen = server.seen();
        seen.iter().filter(|(m, _)| *m == Method::Events).count()
    };
    until(|| streams() >= 2);
    server.answer(Method::Send, json!({}));
    hub.watch(now() + 60_000);
    hub.queue("t", "next", "m2", &[], None).unwrap();
    until(|| said(&hub) == ["next"]);
}

#[test]
fn a_new_chat_whose_first_message_may_not_have_arrived_still_offers_to_retry() {
    let dir = scratch("unsure-new");
    let server = Server::start().unwrap();
    let hub = hub_on(&dir, server.socket().parent().unwrap());
    until(|| server.seen().iter().any(|(m, _)| *m == Method::Events));
    server.handle(Method::Run, |w, p| {
        let run: RunParams = serde_json::from_value(p).unwrap();
        let name = run.name.clone().unwrap();
        w.run(run)?;
        w.terminal(&name)?.session = serde_json::from_value(json!({ "id": "s" })).unwrap();
        w.write(&name, "shed: ACP session ready (s)");
        Ok(json!(w.terminal(&name)?))
    });
    server.fail(Method::Send, stuck());
    let first = ("book the hotel", "r1", [].as_slice());
    let agent = ("x", "X");
    let id = hub.create_later(agent, Path::new(""), first, Recipe::default());
    let id = id.unwrap();
    let shown = || hub.thread(&id).unwrap().1;
    until(|| lock(&hub.live(&id).unwrap()).unproven());
    let name = hub.thread(&id).unwrap().0.terminal;
    let late = |state: &str| Reported {
        state: state.to_owned(),
        ..Reported::default()
    };
    server.with(|w| w.report(&name, late("done"))).unwrap();
    server.with(|w| w.report(&name, late("working"))).unwrap();
    server.with(|w| w.emit(&name, text("mark")));
    until(|| shown().text.contains("mark"));
    hub.watch(now() + 6_000);
    let end = shown();
    assert!(end.state == "unconnected" && end.note.is_some(), "{end:?}");
}

fn answering(name: &str, state: &str) -> (Arc<Hub>, Server) {
    let dir = scratch(name);
    let you =
        json!({ "id": 1, "at": 1, "kind": "you", "text": "pay the invoice", "random_id": "r1" });
    let card = json!({ "id": 2, "at": 2, "kind": "approval", "tool": "Edit", "chosen": "reject", "options": [] });
    let (hub, server) = running_with(&dir, state, &format!("{you}\n{card}\n"));
    until(|| turn(&hub) == state);
    (hub, server)
}

fn answer(hub: &Hub) -> Result<Item, HubError> {
    let q = cooee_core::Queued {
        text: "the blue one".into(),
        random_id: "act-2".into(),
        acted: Some(2),
        ..cooee_core::Queued::default()
    };
    hub.deliver(&hub.live("t").unwrap(), q, "")
}

#[test]
fn an_answer_to_a_card_that_may_have_arrived_waits_in_the_queue_until_the_bot_takes_it() {
    let (hub, server) = answering("unsure-card", "done");
    server.fail(Method::Send, stuck());
    assert_eq!(answer(&hub).unwrap().id, 2);
    assert_eq!(queued(&hub), ["the blue one"]);
    server.with(|w| w.emit("cooee-t", took("the blue one")));
    until(|| queued(&hub).is_empty());
    assert_eq!(sends(&server), 1);
}

#[test]
fn a_retry_that_may_have_arrived_is_not_offered_again() {
    let (hub, server) = answering("unsure-retry", "error");
    server.handle(Method::Send, |w, _| {
        w.emit("cooee-t", took("pay the invoice"));
        Err(stuck())
    });
    hub.resend("t", &Recipe::default()).unwrap();
    until(|| queued(&hub).is_empty());
    hub.resend("t", &Recipe::default()).unwrap();
    assert_eq!((turn(&hub).as_str(), sends(&server)), ("working", 1));
}

#[test]
fn a_retry_that_never_arrived_leaves_the_chat_free() {
    let (hub, server) = answering("unsure-retry-lost", "error");
    server.fail(Method::Send, stuck());
    hub.resend("t", &Recipe::default()).unwrap();
    hub.watch(now() + 6_000);
    server.answer(Method::Send, json!({}));
    hub.queue("t", "next", "m2", &[], None).unwrap();
    until(|| said(&hub).contains(&"next".to_owned()));
    assert_eq!(queued(&hub), ["pay the invoice"]);
}

#[test]
fn a_photo_accepted_while_another_is_sent_does_not_prove_the_other() {
    let dir = scratch("unsure-overlap");
    let (hub, server) = running(&dir, "working");
    server.answer(Method::Upload, json!({ "handle": "h", "size": 1 }));
    server.answer(Method::Send, json!({}));
    let live = hub.live("t").unwrap();
    lock(&live).sending.push("p1".into());
    hub.send("t", "", "p2", &[photo("two.png")], None).unwrap();
    hub.watch(now());
    server.with(|w| w.emit("cooee-t", took("")));
    server.fail(Method::Send, stuck());
    let first = cooee_core::Queued {
        random_id: "p1".into(),
        ..cooee_core::Queued::default()
    };
    let first = hub.deliver(&live, first, "");
    assert!(matches!(first, Err(HubError::Unsure(_))), "{first:?}");
    server.with(|w| w.emit("cooee-t", text("mark")));
    until(|| hub.thread("t").unwrap().1.text.contains("mark"));
    assert!(lock(&live).unproven(), "one arrived, not both");
}

#[test]
fn a_program_left_running_holds_no_later_message() {
    let dir = scratch("unsure-program");
    let (hub, server) = running(&dir, "working");
    let left = |note: &str| {
        let state = Reported {
            state: "running".into(),
            note: Some(note.into()),
            ..Reported::default()
        };
        server.with(|w| w.report("cooee-t", state)).unwrap();
    };
    let stop_reason = "end_turn".to_owned();
    let reply = EventKind::Reply {
        text: "the server is up".into(),
        stop_reason,
    };
    server.with(|w| w.emit("cooee-t", reply));
    left("running: node server (0m)");
    until(|| turn(&hub) == "done");
    hub.pick("t", "gpt-5.5", None).unwrap();
    left("running: node server (1m)");
    server.with(|w| w.emit("cooee-t", text("mark")));
    until(|| hub.thread("t").unwrap().1.text.contains("mark"));
    hub.queue("t", "next", "m2", &[], None).unwrap();
    assert_eq!(said(&hub), ["next"]);
}
