use std::time::Duration;

use super::*;
use crate::hub::tests::text;

fn doubted(hub: &Hub) {
    until(|| turn(hub).0 == "unconnected");
    assert!(turn(hub).1.unwrap().contains("may not have reached"));
    assert_eq!(said(hub, "t"), [""; 0]);
}

#[test]
fn a_message_shed_took_just_before_the_restart_is_not_sent_again_when_its_terminal_is_lost() {
    let (dir, later) = (scratch("tried-lost"), scratch("tried-lost-later"));
    let before = shed();
    let hub = hub_on(&dir, &before);
    before.hold(Method::Send, None);
    let first = ("book the hotel", "r1", [].as_slice());
    let recipe = Recipe {
        instructions: "You are Scout.".to_owned(),
        ..Recipe::default()
    };
    let id = hub.create_later(("x", "X"), Path::new(""), first, recipe);
    let id = id.unwrap();
    until(|| !calls(&before, Method::Send).is_empty());
    let threads = later.join("data/threads");
    copy(&dir.join("data/threads"), &threads);

    let server = shed();
    let hub = reopened(&later, &server);
    until(|| hub.thread(&id).unwrap().1.state == "unconnected");
    hub.finish_starts();
    assert_eq!(calls(&server, Method::Run).len(), 0);
    assert_eq!(calls(&server, Method::Send).len(), 0);
    let kept = hub.store.load(&id).unwrap().first.unwrap();
    assert_eq!(kept.tried, [PROMPT]);
    assert!(kept.failed.unwrap().contains("may not have reached"));
    hub.retry(&id, Recipe::default(), "X").unwrap();
    until(|| said(&hub, &id) == ["book the hotel"]);
    assert_eq!(calls(&server, Method::Send).len(), 1);
    before.release(Method::Send, None);
}

#[test]
fn another_prompt_that_ends_the_same_does_not_prove_the_message_arrived() {
    let dir = scratch("tried-other");
    left_after(&dir, None, &["book the hotel"]);
    let server = shed();
    terminal(&server);
    took(&server, "do not book the hotel");
    let hub = reopened(&dir, &server);
    doubted(&hub);
    assert!(hub.store.load("t").unwrap().first.is_some());
    took(&server, "book the hotel");
    until(|| said(&hub, "t") == ["book the hotel"]);
    assert_eq!(turn(&hub), ("working".to_owned(), None), "proof came late");
    assert_eq!(calls(&server, Method::Send).len(), 0);
}

#[test]
fn a_start_is_finished_while_other_bots_keep_talking() {
    let dir = scratch("tried-busy");
    left(&dir, None);
    let server = shed();
    let world = server.shared();
    let talk = move || world.with(|w| w.emit("cooee-other", text("on and on")));
    talk();
    let hub = hub_on(&dir, &server);
    serve(&hub, &dir, &server);
    until(|| {
        talk();
        cooee_core::clock::sleep(Duration::from_millis(50));
        said(&hub, "t") == ["book the hotel"]
    });
    assert_eq!(calls(&server, Method::Send).len(), 1);
}

#[test]
fn an_agent_that_stops_after_it_took_the_message_ends_the_chat() {
    let dir = scratch("tried-stopped");
    left_after(&dir, None, &[PROMPT]);
    let server = shed();
    terminal(&server);
    working(&server);
    let hub = hub_on(&dir, &server);
    took(&server, PROMPT);
    until(|| said(&hub, "t") == ["book the hotel"]);
    server.with(|w| w.exit(NAME, 1)).unwrap();
    until(|| turn(&hub).0 == "ended");
}

#[test]
fn an_agent_that_took_the_message_and_stopped_while_cooee_was_down_ends_the_chat() {
    let dir = scratch("tried-over");
    left_after(&dir, None, &[PROMPT]);
    let server = shed();
    terminal(&server);
    working(&server);
    took(&server, PROMPT);
    server.with(|w| w.exit(NAME, 1)).unwrap();
    let hub = reopened(&dir, &server);
    until(|| turn(&hub).0 == "ended");
    hub.finish_starts();
    assert_eq!(said(&hub, "t"), ["book the hotel"]);
    assert_eq!(calls(&server, Method::Run).len(), 0);
}

#[test]
fn a_message_shed_refused_counts_as_never_sent() {
    let dir = scratch("tried-refused");
    let server = shed();
    server.fail(Method::Send, RpcError::new(ErrorCode::Limit, "too long"));
    let hub = hub_on(&dir, &server);
    let first = ("book the hotel", "r1", [].as_slice());
    let id = hub.create_later(("x", "X"), Path::new(""), first, Recipe::default());
    let id = id.unwrap();
    let kept = || hub.store.load(&id).unwrap().first.unwrap();
    until(|| kept().failed.is_some());
    assert_eq!(kept().tried, [""; 0]);
}

#[test]
fn a_retry_just_before_the_start_is_finished_sends_the_message_once() {
    let dir = scratch("tried-race");
    left(&dir, None);
    let server = shed();
    let hub = hub_on(&dir, &server);
    "unconnected".clone_into(&mut lock(&hub.live("t").unwrap()).chat.turn.state);
    server.hold(Method::Run, None);
    hub.retry("t", Recipe::default(), "X").unwrap();
    serve(&hub, &dir, &server);
    hub.finish_starts();
    server.release(Method::Run, None);
    until(|| said(&hub, "t") == ["book the hotel"]);
    hub.finish_starts();
    assert_eq!(calls(&server, Method::Run).len(), 1);
    assert_eq!(calls(&server, Method::Send).len(), 1);
}
