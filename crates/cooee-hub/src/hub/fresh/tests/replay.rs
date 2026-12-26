use std::sync::Arc;

use cooee_core::shed_proto::Method;
use serde_json::json;

use super::super::super::tests::{due, scratch, state, text};
use super::super::{super::*, Refresh, summary::ASK};
use super::{away_while, calls, chat, done, missed, reply, summing, told, turn, unheard, until};

#[test]
fn a_turn_seen_to_be_over_stays_over_when_its_start_comes_again() {
    let (hub, server, summary) = summing("fresh-over");
    away_while(&server, |w| {
        w.emit("cooee-t", state("working", None));
        w.emit("cooee-t", text("Book the"));
    });
    let why = told(summary).unwrap_err();
    assert!(why.contains("ended without a summary"), "{why}");
    until(|| hub.thread("t").unwrap().1.state == "done");
}

#[test]
fn a_turn_whose_start_was_missed_is_over_when_shed_says_so() {
    for over in ["done", "error"] {
        let (hub, server) = due(&scratch(&format!("fresh-unseen-{over}")), over);
        server.answer(Method::Send, json!({}));
        unheard(&server);
        let asking = Arc::clone(&hub);
        let summary = std::thread::spawn(move || asking.summarize("t"));
        let live = hub.live("t").unwrap();
        until(|| lock(&live).reach.refresh == Refresh::Asked);
        assert_eq!(hub.thread("t").unwrap().1.state, over);
        missed(&server, over, None);
        hub.reattach().unwrap();
        hub.finish_summaries();
        let why = told(summary).unwrap_err();
        assert!(why.contains("ended without a summary"), "{over}: {why}");
        server.release(Method::Events, None);
    }
}

#[test]
fn a_look_at_shed_from_before_the_summary_was_asked_for_does_not_end_it() {
    let (hub, server) = due(&scratch("fresh-early-look"), "done");
    server.answer(Method::Send, json!({}));
    server.hold(Method::State, None);
    let asking = Arc::clone(&hub);
    let summary = std::thread::spawn(move || asking.summarize("t"));
    let live = hub.live("t").unwrap();
    until(|| calls(&server, Method::State) > 0);
    assert!(lock(&live).reach.refresh == Refresh::Open);
    hub.reattach().unwrap();
    server.release(Method::State, None);
    until(|| lock(&live).reach.refresh == Refresh::Asked);
    server.with(|w| w.emit("cooee-t", turn(ASK)));
    hub.finish_summaries();
    reply(&server, "Book the hotel", "end_turn");
    done(&server, "end_turn");
    assert_eq!(told(summary).unwrap(), "Book the hotel");
}

#[test]
fn a_look_at_shed_counts_once_the_summary_turn_is_seen_though_the_send_still_waits() {
    let (hub, server) = chat("fresh-slow-send");
    server.hold(Method::Send, None);
    let asking = Arc::clone(&hub);
    let summary = std::thread::spawn(move || asking.summarize("t"));
    until(|| calls(&server, Method::Send) > 0);
    server.with(|w| w.emit("cooee-t", turn(ASK)));
    reply(&server, "Book the hotel", "end_turn");
    let live = hub.live("t").unwrap();
    until(|| lock(&live).chat.items.len() > 1);
    missed(&server, "done", Some("end_turn"));
    hub.reattach().unwrap();
    server.release(Method::Send, None);
    assert_eq!(told(summary).unwrap(), "Book the hotel");
}
