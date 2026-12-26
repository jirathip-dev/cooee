use cooee_core::shed_proto::{Method, Reported};
use shed_client::fake::{Server, World};

use super::super::super::tests::{report, state, text};
use super::super::super::*;
use super::{away_while, done, missed, reply, starts, summing, told, turn, unheard, until};

const FAILED: [(&str, Option<&str>); 3] = [
    ("error", None),
    ("rate-limited", Some("3pm")),
    ("done", Some("cancelled")),
];

fn failed(w: &mut World, (state, note): (&str, Option<&str>)) {
    w.terminal("cooee-t").unwrap().reported = Some(Reported {
        state: state.to_owned(),
        note: note.map(str::to_owned),
        ..Reported::default()
    });
}

fn partly(name: &str, end: impl FnOnce(&Hub, &Server)) {
    let (hub, server, summary) = summing(name);
    server.with(|w| w.emit("cooee-t", text("Partial summary")));
    until(|| hub.thread("t").unwrap().1.text == "Partial summary");
    end(&hub, &server);
    assert!(told(summary).is_err(), "{name}");
    until(|| hub.thread("t").unwrap().1.text.is_empty());
    let shown = hub.thread("t").unwrap().1;
    assert_eq!(shown.doing, None, "{name}");
    let terminal = hub.thread("t").unwrap().0.terminal;
    hub.send("t", "good morning", "m1", &[], None).unwrap();
    server.with(|w| {
        w.emit(&terminal, turn("good morning"));
        w.emit(&terminal, text("Hi"));
    });
    until(|| !hub.thread("t").unwrap().1.text.is_empty());
    assert_eq!(hub.thread("t").unwrap().1.text, "Hi", "{name}");
}

#[test]
fn a_summary_whose_reply_is_missed_leaves_nothing_in_the_next_reply() {
    for stop in ["cancelled", "end_turn"] {
        partly(&format!("unsaid-live-{stop}"), |_, server| {
            done(server, stop);
        });
        partly(&format!("unsaid-again-{stop}"), |hub, server| {
            missed(server, "done", Some(stop));
            hub.reattach().unwrap();
            hub.finish_summaries();
        });
    }
    partly("unsaid-error", |_, server| report(server, "error"));
    partly("unsaid-error-again", |hub, server| {
        missed(server, "error", None);
        hub.reattach().unwrap();
    });
}

#[test]
fn a_summary_that_comes_again_in_part_leaves_nothing_in_the_next_reply() {
    partly("unsaid-replay", |_, server| {
        away_while(server, |w| {
            w.emit("cooee-t", state("working", None));
            w.emit("cooee-t", text(", more"));
        });
    });
}

#[test]
fn a_summary_overtaken_once_it_is_over_leaves_nothing_in_the_next_reply() {
    partly("unsaid-overtaken", |hub, server| {
        missed(server, "done", Some("end_turn"));
        hub.reattach().unwrap();
        hub.send("t", "are you there?", "m0", &[], None).unwrap();
    });
}

#[test]
fn a_summary_cut_off_by_a_restart_leaves_nothing_in_the_next_reply() {
    partly("unsaid-restart", |hub, server| {
        starts(server);
        let ended = serde_json::json!({ "state": "gone", "since": 1, "row": "T26" });
        server.with(|w| {
            w.terminal("cooee-t").unwrap().flow = serde_json::from_value(ended).unwrap();
        });
        hub.restart("t", &Recipe::default()).unwrap();
    });
}

#[test]
fn a_reply_that_is_the_summary_leaves_nothing_either() {
    let (hub, server, summary) = summing("unsaid-said");
    server.with(|w| w.emit("cooee-t", text("Book the")));
    reply(&server, "Book the hotel", "end_turn");
    done(&server, "end_turn");
    assert_eq!(told(summary).unwrap(), "Book the hotel");
    assert_eq!(hub.thread("t").unwrap().1.text, "");
}

fn failed_again(name: &str, end: (&str, Option<&str>), whole: bool) {
    partly(name, |_, server| {
        away_while(server, |w| {
            failed(w, end);
            w.emit("cooee-t", state("working", None));
            w.emit("cooee-t", text(", more"));
            if whole {
                w.emit("cooee-t", state(end.0, end.1));
            }
        });
    });
}

#[test]
fn a_failed_summary_that_comes_again_leaves_nothing_in_the_next_reply() {
    std::thread::scope(|all| {
        for (n, end) in FAILED.into_iter().enumerate() {
            for whole in [true, false] {
                let name = format!("unsaid-failed-{n}-{whole}");
                all.spawn(move || failed_again(&name, end, whole));
            }
        }
    });
}

#[test]
fn a_failed_summary_keeps_the_state_shed_says_when_its_start_comes_again() {
    let (hub, server, summary) = summing("unsaid-failed-state");
    away_while(&server, |w| {
        failed(w, ("error", Some("no response")));
        w.emit("cooee-t", state("working", None));
        w.emit("cooee-t", text("Book the"));
    });
    assert!(told(summary).is_err());
    let shown = hub.thread("t").unwrap().1;
    assert_eq!(shown.state, "error");
    assert_eq!(shown.note.as_deref(), Some("no response"));
}

fn failed_overtaken(name: &str, looked: bool, whole: bool) {
    let (hub, server, summary) = summing(name);
    server.with(|w| w.emit("cooee-t", text("Partial summary")));
    until(|| hub.thread("t").unwrap().1.text == "Partial summary");
    unheard(&server);
    server.with(|w| {
        failed(w, ("error", None));
        w.emit("cooee-t", text(", more"));
        if whole {
            w.emit("cooee-t", state("error", None));
        }
    });
    if looked {
        hub.reattach().unwrap();
    }
    hub.send("t", "good morning", "m1", &[], None).unwrap();
    assert!(told(summary).is_err(), "{name}");
    server.with(|w| {
        w.emit("cooee-t", turn("good morning"));
        w.emit("cooee-t", text("Hi"));
    });
    server.release(Method::Events, None);
    until(|| hub.thread("t").unwrap().1.text.ends_with("Hi"));
    assert_eq!(hub.thread("t").unwrap().1.text, "Hi", "{name}");
}

#[test]
fn a_failed_summary_overtaken_before_it_comes_again_leaves_nothing_in_the_next_reply() {
    std::thread::scope(|all| {
        for (looked, whole) in [(true, true), (true, false), (false, true)] {
            let name = format!("unsaid-failed-overtaken-{looked}-{whole}");
            all.spawn(move || failed_overtaken(&name, looked, whole));
        }
    });
}

#[test]
fn a_message_sent_during_the_summary_leaves_what_it_says_on_show() {
    let (hub, server, summary) = summing("unsaid-still-going");
    server.with(|w| w.emit("cooee-t", text("Book")));
    until(|| hub.thread("t").unwrap().1.text == "Book");
    hub.send("t", "good morning", "m1", &[], None).unwrap();
    assert!(told(summary).is_err());
    server.with(|w| {
        w.emit("cooee-t", turn("good morning"));
        w.emit("cooee-t", text(" the hotel"));
    });
    until(|| hub.thread("t").unwrap().1.text == "Book the hotel");
}

#[test]
fn a_summary_whose_agent_stopped_unseen_leaves_nothing_in_the_next_reply() {
    let (hub, server, summary) = summing("unsaid-stopped");
    starts(&server);
    let mut last = 0;
    away_while(&server, |w| {
        last = w.emit("cooee-t", text("Partial summary"));
        w.exit("cooee-t", 1).unwrap();
    });
    assert!(told(summary).is_err());
    let live = hub.live("t").unwrap();
    until(|| lock(&live).applied > last);
    hub.restart("t", &Recipe::default()).unwrap();
    hub.send("t", "good morning", "m1", &[], None).unwrap();
    let terminal = hub.thread("t").unwrap().0.terminal;
    server.with(|w| {
        w.emit(&terminal, turn("good morning"));
        w.emit(&terminal, text("Hi"));
    });
    until(|| hub.thread("t").unwrap().1.text.ends_with("Hi"));
    assert_eq!(hub.thread("t").unwrap().1.text, "Hi");
}
