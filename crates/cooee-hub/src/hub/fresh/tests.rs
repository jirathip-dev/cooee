use std::{sync::Arc, thread::JoinHandle};

use cooee_core::{
    Body, Item,
    shed_proto::{ErrorCode, EventKind, Method, Reported, RpcError, RunParams},
};
use serde_json::json;
use shed_client::fake::{Server, World};

use super::super::tests::{due, report, scratch, state, text, until};
use super::{super::*, summary::ASK};

mod close;
mod ending;
mod renew;
mod replay;
mod reserve;
mod turn;
mod unsaid;

type Summary = JoinHandle<Result<String, HubError>>;

fn chat(name: &str) -> (Arc<Hub>, Server) {
    let (hub, server) = due(&scratch(name), "done");
    server.answer(Method::Send, json!({}));
    (hub, server)
}

fn asking(name: &str) -> (Arc<Hub>, Server, Summary) {
    let (hub, server) = chat(name);
    let asking = Arc::clone(&hub);
    let summary = std::thread::spawn(move || asking.summarize("t"));
    until(|| server.seen().iter().any(|(m, _)| *m == Method::Send));
    until(|| hub.thread("t").unwrap().1.state == "working");
    (hub, server, summary)
}

fn summing(name: &str) -> (Arc<Hub>, Server, Summary) {
    let (hub, server, summary) = asking(name);
    server.with(|w| w.emit("cooee-t", turn(ASK)));
    (hub, server, summary)
}

fn turn(prompt: &str) -> EventKind {
    EventKind::Turn {
        prompt: prompt.to_owned(),
        agent: Vec::new(),
    }
}

fn told(summary: Summary) -> Result<String, String> {
    until(|| summary.is_finished());
    summary.join().unwrap().map_err(|e| e.to_string())
}

fn ends_unsaid(name: &str, end: impl FnOnce(&Hub, &Server)) {
    let (hub, server, summary) = summing(name);
    end(&hub, &server);
    let why = told(summary).unwrap_err();
    assert!(why.contains("ended without a summary"), "{name}: {why}");
}

fn said(text: &str, stop_reason: &str) -> EventKind {
    EventKind::Reply {
        text: text.to_owned(),
        stop_reason: stop_reason.to_owned(),
    }
}

fn reply(server: &Server, text: &str, stop_reason: &str) {
    server.with(|w| w.emit("cooee-t", said(text, stop_reason)));
}

fn done(server: &Server, stop: &str) {
    server.with(|w| w.emit("cooee-t", state("done", Some(stop))));
}

fn missed(server: &Server, state: &str, note: Option<&str>) {
    let reported = Reported {
        state: state.to_owned(),
        note: note.map(str::to_owned),
        ..Reported::default()
    };
    server.with(|w| w.terminal("cooee-t").unwrap().reported = Some(reported));
}

fn starts(server: &Server) {
    server.handle(Method::Run, |w, p| {
        let run: RunParams = serde_json::from_value(p).unwrap();
        let name = run.name.clone().unwrap();
        w.run(run)?;
        w.terminal(&name)?.session = serde_json::from_value(json!({ "id": "s" })).unwrap();
        w.write(&name, "shed: ACP session ready (s)");
        Ok(json!(w.terminal(&name)?))
    });
}

fn divided(hub: &Hub) -> bool {
    let items = hub.slice("t", None, 50, 0).unwrap().items;
    let divider = |i: &Item| matches!(i.body, Body::Fresh { .. });
    items.iter().any(divider)
}

fn calls(server: &Server, method: Method) -> usize {
    let seen = server.seen();
    seen.iter().filter(|(m, _)| *m == method).count()
}

fn unheard(server: &Server) {
    let follows = calls(server, Method::Events);
    server.hold(Method::Events, None);
    server.with(World::close_streams);
    until(|| calls(server, Method::Events) > follows);
}

fn away_while(server: &Server, act: impl FnOnce(&mut World)) {
    server.with(|w| {
        w.close_streams();
        let reported = &mut w.terminal("cooee-t").unwrap().reported;
        *reported = Some(Reported {
            state: "done".to_owned(),
            note: Some("end_turn".to_owned()),
            ..Reported::default()
        });
        act(w);
    });
}

fn kept(name: &str, settle: impl FnOnce(&Hub, &Server)) {
    let (hub, server, summary) = summing(name);
    starts(&server);
    reply(&server, "Book the hotel", "end_turn");
    until(|| hub.thread("t").unwrap().1.state == "done");
    settle(&hub, &server);
    let summary = told(summary).unwrap();
    assert_eq!(summary, "Book the hotel", "{name}");
    assert!(!divided(&hub), "{name}");
    hub.renew("t", &Recipe::default(), Some(&summary)).unwrap();
    let items = hub.slice("t", None, 50, 0).unwrap().items;
    let kept = |i: &Item| matches!(&i.body, Body::Fresh { summary } if summary == "Book the hotel");
    assert!(items.iter().any(kept), "{name}: {items:?}");
}

#[test]
fn a_failed_summary_is_not_waited_for_and_the_owners_message_goes() {
    let (hub, server, summary) = summing("fresh-failed");
    report(&server, "error");
    assert!(told(summary).is_err());
    let sent = hub.send("t", "good morning", "m1", &[], None).unwrap();
    assert!(matches!(sent.body, Body::You { .. }), "{sent:?}");
}

#[test]
fn a_cancelled_summary_is_not_waited_for() {
    ends_unsaid("fresh-cancelled", |_, server| {
        reply(server, "So far you", "cancelled");
    });
}

#[test]
fn a_reply_cut_short_by_a_limit_or_a_sign_in_is_no_summary() {
    for stop in ["rate_limited", "auth_error", "end_turn"] {
        ends_unsaid(&format!("fresh-{stop}"), |_, server| {
            reply(server, "", stop);
        });
    }
    for stop in [
        "rate_limited",
        "auth_error",
        "max_tokens",
        "max_turn_requests",
        "refusal",
    ] {
        ends_unsaid(&format!("fresh-partly-{stop}"), |_, server| {
            reply(server, "So far you", stop);
            done(server, stop);
        });
    }
    ends_unsaid("fresh-limited", |_, server| report(server, "rate-limited"));
}

#[test]
fn a_notice_of_a_limit_is_no_summary_and_the_chat_keeps_its_context() {
    let (hub, server, summary) = summing("fresh-notice");
    reply(&server, "You've hit your limit, resets 3pm", "end_turn");
    until(|| hub.thread("t").unwrap().1.state == "done");
    assert!(!summary.is_finished());
    report(&server, "rate-limited");
    assert!(told(summary).is_err());
    assert!(!divided(&hub));
}

#[test]
fn a_turn_cut_short_ends_the_summary_when_its_reply_is_missed() {
    for stop in ["cancelled", "max_tokens", "refusal"] {
        ends_unsaid(&format!("fresh-missed-{stop}"), |_, server| {
            done(server, stop);
        });
        ends_unsaid(&format!("fresh-reattach-{stop}"), |hub, server| {
            missed(server, "done", Some(stop));
            hub.reattach().unwrap();
        });
    }
}

#[test]
fn a_summary_ends_with_its_agent() {
    ends_unsaid("fresh-exit", |_, server| {
        server.with(|w| w.exit("cooee-t", 1)).unwrap();
    });
    ends_unsaid("fresh-said-exit", |_, server| {
        reply(server, "So far you", "end_turn");
        server.with(|w| w.exit("cooee-t", 1)).unwrap();
    });
    ends_unsaid("fresh-said-unlinked", |hub, server| {
        reply(server, "So far you", "end_turn");
        until(|| hub.thread("t").unwrap().1.state == "done");
        server.fail(Method::Get, RpcError::new(ErrorCode::NoLink, "down"));
        hub.reattach().unwrap();
    });
    ends_unsaid("fresh-close", |hub, _| hub.close("t").unwrap());
    ends_unsaid("fresh-gone", |hub, server| {
        for method in [Method::Send, Method::Input] {
            let gone = RpcError::new(ErrorCode::NoSuchTerminal, "cooee-t");
            server.fail(method, gone);
        }
        hub.cancel("t").unwrap();
    });
}

#[test]
fn a_summary_ends_when_its_failure_is_only_seen_on_reattaching() {
    ends_unsaid("fresh-reattach", |hub, server| {
        missed(server, "error", None);
        hub.reattach().unwrap();
    });
}

#[test]
fn a_summary_ends_when_its_agent_is_started_again() {
    ends_unsaid("fresh-restart", |hub, server| {
        starts(server);
        let ended = json!({ "state": "gone", "since": 1, "row": "T26" });
        server.with(|w| {
            w.terminal("cooee-t").unwrap().flow = serde_json::from_value(ended).unwrap();
        });
        hub.restart("t", &Recipe::default()).unwrap();
    });
}

#[test]
fn a_summary_the_agent_gives_is_kept_as_the_divider() {
    kept("fresh-said", |_, server| done(server, "end_turn"));
    kept("fresh-said-left", |_, server| report(server, "running"));
    kept("fresh-said-next", |_, server| {
        server.with(|w| w.emit("cooee-t", text("Next")));
    });
    kept("fresh-said-reattach", |hub, server| {
        missed(server, "done", Some("end_turn"));
        hub.reattach().unwrap();
    });
}

#[test]
fn a_whole_turn_whose_reply_is_missed_ends_the_summary() {
    ends_unsaid("fresh-missed-live", |_, server| done(server, "end_turn"));
    ends_unsaid("fresh-missed-quiet", |_, server| away_while(server, |_| ()));
    ends_unsaid("fresh-missed-reset", |_, server| {
        away_while(server, |w| _ = w.forget(5));
    });
    ends_unsaid("fresh-missed-replay", |_, server| {
        away_while(server, |w| {
            w.emit("cooee-t", text("Book"));
            w.emit("cooee-t", state("done", Some("end_turn")));
        });
    });
}

#[test]
fn a_reply_that_comes_again_on_reconnecting_is_the_summary() {
    for (name, settled) in [("fresh-again", true), ("fresh-again-unsettled", false)] {
        let (hub, server, summary) = summing(name);
        away_while(&server, |w| {
            w.emit("cooee-t", text("Book the hotel"));
            w.emit("cooee-t", said("Book the hotel", "end_turn"));
            if settled {
                w.emit("cooee-t", state("done", Some("end_turn")));
            }
        });
        assert_eq!(told(summary).unwrap(), "Book the hotel", "{name}");
        drop(hub);
    }
}

#[test]
fn a_reply_to_a_later_message_is_never_the_summary() {
    let (hub, server, summary) = summing("fresh-later");
    missed(&server, "done", Some("end_turn"));
    hub.reattach().unwrap();
    hub.send("t", "What is 2+2?", "m1", &[], None).unwrap();
    reply(&server, "Four", "end_turn");
    done(&server, "end_turn");
    assert!(told(summary).is_err());
    ends_unsaid("fresh-later-turn", |_, server| {
        server.with(|w| w.emit("cooee-t", turn("typed in the terminal")));
        reply(server, "Four", "end_turn");
    });
}

#[test]
fn a_terminal_lost_after_the_reply_ends_the_summary() {
    ends_unsaid("fresh-lost", |hub, server| {
        reply(server, "Book the hotel", "end_turn");
        until(|| hub.thread("t").unwrap().1.state == "done");
        let lost = json!({ "event": "flow", "flow": "terminal", "id": "x", "from": "running",
            "to": "exited", "fact": "lost", "row": "T9" });
        let lost: EventKind = serde_json::from_value(lost).unwrap();
        server.with(|w| w.emit("cooee-t", lost));
    });
}
