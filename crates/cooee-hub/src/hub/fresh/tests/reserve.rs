use std::sync::Arc;

use cooee_core::{
    Item,
    shed_proto::{ErrorCode, Method, RpcError},
};
use serde_json::json;
use shed_client::fake::Server;

use super::super::super::tests::state;
use super::super::{super::*, Refresh};
use super::{calls, chat, done, missed, reply, summing, told, turn, unheard, until};

fn refused(hub: &Hub) {
    let why = hub.summarize("t").unwrap_err().to_string();
    assert!(why.contains("not due a fresh start"), "{why}");
    let live = hub.live("t").unwrap();
    assert!(lock(&live).reach.refresh == Refresh::No);
}

type Asking = std::thread::JoinHandle<Result<String, HubError>>;

fn asking_held(name: &str, method: Method) -> (Arc<Hub>, Server, Asking) {
    let (hub, server) = chat(name);
    server.hold(method, None);
    let before = calls(&server, method);
    let asking = Arc::clone(&hub);
    let summary = std::thread::spawn(move || asking.summarize("t"));
    until(|| calls(&server, method) > before);
    (hub, server, summary)
}

fn sending(hub: &Arc<Hub>) -> std::thread::JoinHandle<Result<Item, HubError>> {
    let sender = Arc::clone(hub);
    let sent = std::thread::spawn(move || sender.send("t", "What is 2+2?", "m1", &[], None));
    let live = hub.live("t").unwrap();
    until(|| lock(&live).reach.refresh == Refresh::Overtaken);
    sent
}

fn prompts(server: &Server) -> Vec<String> {
    let seen = server.seen();
    let sends = seen.iter().filter(|(m, _)| *m == Method::Send);
    sends
        .map(|(_, p)| p["text"].as_str().unwrap().to_owned())
        .collect()
}

fn asked(server: &Server) -> usize {
    let all = prompts(server);
    all.iter().filter(|p| p.contains(super::ASK)).count()
}

#[test]
fn a_message_that_starts_before_the_summary_is_asked_for_calls_it_off() {
    let (hub, server) = chat("fresh-raced");
    assert!(hub.fresh_due("t"));
    hub.send("t", "What is 2+2?", "m1", &[], None).unwrap();
    refused(&hub);
    server.with(|w| w.emit("cooee-t", turn("What is 2+2?")));
    until(|| hub.thread("t").unwrap().1.state == "working");
    refused(&hub);
    reply(&server, "Four", "end_turn");
    done(&server, "end_turn");
    until(|| hub.thread("t").unwrap().1.state == "done");
    refused(&hub);
    assert_eq!(asked(&server), 0);
}

#[test]
fn a_message_on_its_way_holds_the_summary_off() {
    let (hub, server) = chat("fresh-sending");
    server.hold(Method::Send, None);
    let sender = Arc::clone(&hub);
    let sent = std::thread::spawn(move || sender.send("t", "What is 2+2?", "m1", &[], None));
    until(|| calls(&server, Method::Send) > 0);
    assert!(!hub.fresh_due("t"));
    refused(&hub);
    server.release(Method::Send, None);
    sent.join().unwrap().unwrap();
    assert_eq!(asked(&server), 0);
}

#[test]
fn a_message_shed_took_holds_the_summary_off_before_its_turn_shows() {
    let (hub, server) = chat("fresh-unseen");
    unheard(&server);
    hub.send("t", "What is 2+2?", "m1", &[], None).unwrap();
    assert_eq!(hub.thread("t").unwrap().1.state, "done");
    lock(&hub.live("t").unwrap())
        .chat
        .items
        .last_mut()
        .unwrap()
        .at = 1;
    assert!(!hub.fresh_due("t"));
    refused(&hub);
    assert_eq!(asked(&server), 0);
    missed(&server, "done", Some("end_turn"));
    hub.reattach().unwrap();
    assert!(hub.fresh_due("t"), "its turn is over");
    server.release(Method::Events, None);
}

#[test]
fn a_message_that_may_have_arrived_holds_the_summary_off() {
    let (hub, server) = chat("fresh-unsure");
    let stuck = RpcError::new(ErrorCode::Internal, "no answer");
    server.fail(Method::Send, stuck);
    assert!(hub.send("t", "What is 2+2?", "m1", &[], None).is_err());
    assert!(lock(&hub.live("t").unwrap()).unproven());
    server.answer(Method::Send, json!({}));
    refused(&hub);
    assert_eq!(asked(&server), 0);
}

#[test]
fn only_one_summary_is_asked_for_at_a_time() {
    let (hub, server, summary) = summing("fresh-twice");
    refused_while_open(&hub);
    reply(&server, "Book the hotel", "end_turn");
    done(&server, "end_turn");
    assert_eq!(told(summary).unwrap(), "Book the hotel");
    assert_eq!(asked(&server), 1);
}

fn refused_while_open(hub: &Hub) {
    assert!(hub.summarize("t").is_err());
    assert!(lock(&hub.live("t").unwrap()).reach.refresh.open());
}

#[test]
fn a_chat_closed_before_the_summary_is_asked_for_is_left_alone() {
    let (hub, server) = chat("fresh-shut");
    assert!(hub.fresh_due("t"));
    hub.close("t").unwrap();
    refused(&hub);
    assert_eq!(asked(&server), 0);
}

#[test]
fn a_turn_that_starts_while_the_terminal_is_marked_working_keeps_the_summary_unasked() {
    let (hub, server, summary) = asking_held("fresh-overtaken-turn", Method::State);
    server.with(|w| w.emit("cooee-t", turn("typed in the terminal")));
    let live = hub.live("t").unwrap();
    until(|| lock(&live).reach.refresh == Refresh::Overtaken);
    let marked = calls(&server, Method::State);
    server.release(Method::State, None);
    let why = told(summary).unwrap_err();
    assert!(why.contains("went to the old session"), "{why}");
    assert_eq!(asked(&server), 0);
    assert_eq!(calls(&server, Method::State), marked, "its turn goes on");
}

#[test]
fn a_message_sent_while_the_terminal_is_marked_working_goes_alone() {
    let (hub, server, summary) = asking_held("fresh-overtaken-send", Method::State);
    let sent = sending(&hub);
    server.release(Method::State, None);
    assert!(told(summary).is_err());
    sent.join().unwrap().unwrap();
    let all = prompts(&server);
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0].contains("What is 2+2?"), "{all:?}");
}

#[test]
fn a_message_sent_while_the_summary_is_being_asked_for_goes_after_it() {
    let (hub, server, summary) = asking_held("fresh-overtaken-giving", Method::Send);
    let sent = sending(&hub);
    for _ in 0..50 {
        hub.reattach().unwrap();
    }
    assert_eq!(prompts(&server).len(), 1);
    server.release(Method::Send, None);
    assert!(told(summary).is_err());
    sent.join().unwrap().unwrap();
    let all = prompts(&server);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all[0].contains(super::ASK) && all[1].contains("What is 2+2?"));
}

#[test]
fn a_chat_that_fails_while_the_terminal_is_marked_working_is_not_asked_for_a_summary() {
    let (hub, server, summary) = asking_held("fresh-failed-early", Method::State);
    server.with(|w| w.emit("cooee-t", state("error", None)));
    until(|| hub.thread("t").unwrap().1.state == "error");
    server.release(Method::State, None);
    let why = told(summary).unwrap_err();
    assert!(why.contains("ended without a summary"), "{why}");
    assert_eq!(asked(&server), 0);
}

#[test]
fn a_chat_closed_while_the_terminal_is_marked_working_is_not_asked_for_a_summary() {
    let (hub, server, summary) = asking_held("fresh-shut-late", Method::State);
    hub.close("t").unwrap();
    server.release(Method::State, None);
    assert!(told(summary).is_err());
    assert_eq!(asked(&server), 0);
    assert!(hub.thread("t").unwrap().0.closed);
}
