use cooee_core::{
    Queued,
    shed_proto::{Event, EventKind, Reported},
};

use super::*;
use crate::hub::{now, tests::event};

const REACHED: [Method; 9] = [
    Method::Get,
    Method::Exec,
    Method::Send,
    Method::Upload,
    Method::Keys,
    Method::Kill,
    Method::Rm,
    Method::State,
    Method::Run,
];

pub(super) fn unlink(server: &Server) {
    for method in REACHED {
        let down = "cooee-computer: link down since 1798250000";
        server.fail(method, RpcError::new(ErrorCode::NoLink, down));
    }
}

pub(super) fn link(server: &Server) {
    runs_there(server);
    server.handle(Method::Get, |w, p| {
        Ok(json!(w.terminal(p["name"].as_str().unwrap())?))
    });
    server.handle(Method::State, |w, p| {
        let state: Reported = serde_json::from_value(p.clone()).unwrap();
        Ok(json!(w.report(p["name"].as_str().unwrap(), state)?))
    });
    server.answer(Method::Send, json!({}));
    server.answer(Method::Exec, json!(ExecResult::default()));
    server.answer(Method::Kill, json!({}));
    server.handle(Method::Rm, |w, p| {
        w.terminals.remove(p["name"].as_str().unwrap());
        Ok(json!({}))
    });
}

fn working(name: &str) -> (Server, Arc<Hub>, Thread) {
    let server = shed_with_a_computer();
    let (dir, hub) = opened(name, &server);
    turn_on(&dir);
    link(&server);
    let chat = start(&hub, &scout());
    until(|| state(&hub, &chat) == "working");
    (server, hub, chat)
}

pub(super) fn state(hub: &Hub, chat: &Thread) -> String {
    hub.thread(&chat.id).unwrap().1.state
}

pub(super) fn said(hub: &Hub, chat: &Thread) -> Vec<String> {
    let live = hub.live(&chat.id).unwrap();
    let live = lock(&live);
    let lines = live.chat.items.iter().filter_map(|i| match &i.body {
        Body::Note { text } | Body::Ended { text } => Some(text.clone()),
        _ => None,
    });
    lines.collect()
}

pub(super) fn lose(server: &Server, terminal: &str) {
    server.with(|w| {
        let t = w.terminal(terminal).unwrap();
        t.flow =
            serde_json::from_value(json!({ "state": "gone", "since": 1, "row": "T26" })).unwrap();
        t.pid = None;
    });
}

#[test]
fn a_turn_under_way_says_the_computer_is_off_and_goes_on_when_the_bot_still_runs() {
    let (server, hub, chat) = working("away-blip");
    unlink(&server);
    hub.watch(now());
    hub.watch(now());
    let turn = hub.thread(&chat.id).unwrap().1;
    assert_eq!(turn.state, "blocked");
    assert!(turn.note.unwrap().contains("computer is off"));
    let lines = said(&hub, &chat);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("computer is off or still starting"),
        "{lines:?}"
    );

    link(&server);
    hub.watch(now());
    let turn = hub.thread(&chat.id).unwrap().1;
    assert_eq!((turn.state.as_str(), turn.note), ("working", None));
    assert_eq!(said(&hub, &chat).len(), 1);
}

#[test]
fn stop_ends_a_turn_while_the_computer_is_off_and_its_bot_is_closed_once_it_is_back() {
    let (server, hub, chat) = working("away-stop");
    unlink(&server);
    hub.watch(now());
    hub.cancel(&chat.id).unwrap();
    assert_eq!(state(&hub, &chat), "ended");
    assert!(said(&hub, &chat)[1].contains("Stopped while"));
    let fresh = hub.renew(&chat.id, &scout(), None).unwrap_err().to_string();
    assert!(!fresh.contains("under way"), "{fresh}");

    link(&server);
    hub.watch(now());
    assert!(!server.with(|w| w.terminals.contains_key(&chat.terminal)));
    assert!(lock(&hub.discarded).is_empty());
}

#[test]
fn a_chat_closes_while_the_computer_is_off() {
    let (server, hub, chat) = working("away-close");
    unlink(&server);
    hub.close(&chat.id).unwrap();
    assert!(hub.thread(&chat.id).unwrap().0.closed);
    link(&server);
    hub.watch(now());
    assert!(!server.with(|w| w.terminals.contains_key(&chat.terminal)));
}

#[test]
fn a_turn_lost_when_the_computer_starts_again_ends_and_the_next_message_goes_on() {
    let (server, hub, chat) = working("away-back");
    unlink(&server);
    hub.watch(now());
    link(&server);
    lose(&server, &chat.terminal);
    hub.watch(now());
    assert_eq!(state(&hub, &chat), "ended");
    assert!(said(&hub, &chat)[1].contains("computer started again"));

    let no_terminal = RpcError::new(ErrorCode::NoSuchTerminal, "it is gone");
    server.fail(Method::Upload, no_terminal);
    let file = Upload {
        name: "photo.png".to_owned(),
        data: b"x".to_vec(),
    };
    for (state, files) in [("ended", vec![]), ("done", vec![file])] {
        state.clone_into(&mut lock(&hub.live(&chat.id).unwrap()).chat.turn.state);
        let sent = hub.send(&chat.id, "go on", "r2", &files, None).unwrap_err();
        let gone =
            matches!(&sent, HubError::Shed(e) if e.code() == Some(ErrorCode::NoSuchTerminal));
        assert!(gone, "its agent starts again: {sent:?}");
    }
    hub.restart(&chat.id, &scout()).unwrap();
    hub.send(&chat.id, "go on", "r2", &[], None).unwrap();
    assert_ne!(hub.thread(&chat.id).unwrap().0.terminal, chat.terminal);
}

#[test]
fn a_lost_agent_ends_its_turn_at_once_and_leaves_an_idle_chat_alone() {
    let (server, hub, chat) = working("away-lost");
    let lost = |from: &str| {
        let lost = json!({ "event": "flow", "flow": "terminal", "id": "x", "from": from,
            "to": "exited", "fact": "lost", "row": "T9" });
        let lost: EventKind = serde_json::from_value(lost).unwrap();
        server.with(|w| w.emit(&chat.terminal, lost));
    };
    lost("running");
    until(|| state(&hub, &chat) == "ended");
    assert!(said(&hub, &chat)[0].contains("computer started again"));

    "done".clone_into(&mut lock(&hub.live(&chat.id).unwrap()).chat.turn.state);
    let seen = lock(&hub.live(&chat.id).unwrap()).applied;
    lost("done");
    until(|| lock(&hub.live(&chat.id).unwrap()).applied > seen);
    assert_eq!(state(&hub, &chat), "done");
}

#[test]
fn a_turn_cut_off_by_a_cooee_update_is_settled_once_the_computer_is_back() {
    let (server, hub, chat) = working("away-update");
    let idle = hub.create("claude-acp", Path::new(""), "hi", "r9", &scout());
    let idle = hub.thread(&idle.unwrap()).unwrap().0;
    let reply = Body::Agent {
        text: "hi".to_owned(),
        stop_reason: "end_turn".to_owned(),
    };
    lock(&hub.live(&idle.id).unwrap()).chat.push(1, 0, reply);
    for c in [&chat, &idle] {
        until(|| state(&hub, c) == "working");
        lock(&hub.live(&c.id).unwrap()).chat.turn.state.clear();
    }
    unlink(&server);
    hub.reattach().unwrap();
    assert_eq!(state(&hub, &chat), "blocked");
    assert!(said(&hub, &chat)[0].contains("computer is off"));
    assert_eq!(said(&hub, &idle), Vec::<String>::new());

    link(&server);
    for c in [&chat, &idle] {
        lose(&server, &c.terminal);
    }
    hub.watch(now());
    assert_eq!(state(&hub, &chat), "ended");
    assert_eq!(state(&hub, &idle), "done");
    assert_eq!(said(&hub, &idle), Vec::<String>::new());
}

#[test]
fn a_message_queued_before_the_computer_went_off_is_kept() {
    let (server, hub, chat) = working("away-queue");
    unlink(&server);
    let queue = |id: &str| hub.queue(&chat.id, "and then", id, &[], None).unwrap();
    assert_eq!(queue("q1").len(), 1);
    hub.watch(now());
    hub.cancel(&chat.id).unwrap();
    let kept: Vec<Queued> = hub.thread(&chat.id).unwrap().0.queue;
    assert_eq!(kept.len(), 1);
}

pub(super) fn emit(server: &Server, hub: &Hub, chat: &Thread, event: Value) {
    let before = lock(&hub.live(&chat.id).unwrap()).applied;
    let terminal = hub.thread(&chat.id).unwrap().0.terminal;
    let kind: EventKind = serde_json::from_value(event).unwrap();
    server.with(|w| w.emit(&terminal, kind));
    until(|| lock(&hub.live(&chat.id).unwrap()).applied > before);
}

fn sample() -> Value {
    json!({ "event": "resources", "rss_mb": 1, "cpu_pct": 0 })
}

pub(super) fn lost_event() -> Value {
    json!({ "event": "flow", "flow": "terminal", "id": "x", "from": "running", "to": "exited",
        "fact": "lost", "row": "T9" })
}

#[test]
fn a_chat_stopped_while_the_computer_was_off_stays_stopped_when_it_is_back() {
    let (server, hub, chat) = working("away-stay");
    unlink(&server);
    hub.watch(now());
    hub.cancel(&chat.id).unwrap();
    let lines = said(&hub, &chat);
    link(&server);
    let working = json!({ "event": "state", "state": "working" });
    for (seq, kind) in (900..).zip([sample(), working, lost_event()]) {
        let kind = serde_json::from_value(kind).unwrap();
        hub.apply(Event {
            name: chat.terminal.clone(),
            ..event(&chat.id, seq, kind)
        });
        assert_eq!(state(&hub, &chat), "ended");
    }
    hub.watch(now());
    emit(&server, &hub, &chat, lost_event());
    emit(&server, &hub, &chat, json!({ "event": "killed" }));
    assert_eq!(state(&hub, &chat), "ended");
    assert_eq!(said(&hub, &chat), lines);
}

#[test]
fn a_chat_waiting_for_a_yes_still_waits_for_it_when_the_computer_is_back() {
    let (server, hub, chat) = working("away-yes");
    let asks = json!({ "state": "blocked", "note": "may I?" });
    let asks: Reported = serde_json::from_value(asks).unwrap();
    server.with(|w| w.report(&chat.terminal, asks).unwrap());
    until(|| state(&hub, &chat) == "blocked");
    for _ in 0..2 {
        unlink(&server);
        hub.watch(now());
        let off = hub.thread(&chat.id).unwrap().1.note.unwrap();
        assert!(off.contains("computer is off"), "{off}");
        link(&server);
        emit(&server, &hub, &chat, sample());
        let turn = hub.thread(&chat.id).unwrap().1;
        assert_eq!(turn.state, "blocked");
        assert_eq!(turn.note.as_deref(), Some("may I?"));
    }
    assert_eq!(said(&hub, &chat).len(), 1, "one line is enough");
}

#[test]
fn an_agent_started_after_its_turn_was_lost_waits_for_a_message() {
    let (server, hub, chat) = working("away-fresh");
    unlink(&server);
    hub.watch(now());
    link(&server);
    lose(&server, &chat.terminal);
    hub.watch(now());
    hub.restart(&chat.id, &scout()).unwrap();
    assert_eq!(state(&hub, &chat), "done");
    emit(&server, &hub, &chat, sample());
    assert_eq!(state(&hub, &chat), "done");
}
