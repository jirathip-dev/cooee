use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use cooee_core::{
    Body, Member,
    shed_proto::{ErrorCode, EventKind, Input, Method, RpcError, RunParams},
};
use serde_json::{Value, json};
use shed_client::fake::Server;

use super::super::super::super::{
    Hub, lock, now,
    tests::{event, hub_on, scratch, state, until},
};
use super::{group, member, runs, starts, stored};

fn seated(dir: &Path) -> (Arc<Hub>, Server) {
    let you = json!({ "id": 1, "at": 1, "speaker": "owner", "kind": "you", "text": "book the red hotel", "random_id": "r" });
    group(dir, &[you]);
    let server = Server::start().unwrap();
    let run = RunParams {
        name: Some("cooee-s1".to_owned()),
        acp: Some("x".to_owned()),
        ..RunParams::default()
    };
    server.with(|w| w.run(run)).unwrap();
    let hub = hub_on(dir, &server);
    starts(&hub, &server);
    (hub, server)
}

fn exited(name: &str) -> (Arc<Hub>, Server) {
    let dir = scratch(name);
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    server.with(|w| w.exit("cooee-s1", 1)).unwrap();
    until(|| hub.thread("s1").unwrap().1.state == "ended");
    (hub, server)
}

fn calls(server: &Server, method: Method) -> Vec<Value> {
    let seen = server.seen().into_iter();
    seen.filter(|(m, _)| *m == method).map(|(_, p)| p).collect()
}

fn inputs(server: &Server) -> Vec<(String, Input)> {
    let sent = calls(server, Method::Send).into_iter();
    sent.map(|p| {
        let text = p["text"].as_str().unwrap().trim_start_matches('\u{1e}');
        let input = serde_json::from_str(text.trim()).unwrap();
        (p["name"].as_str().unwrap().to_owned(), input)
    })
    .collect()
}

fn prompts(server: &Server) -> Vec<(String, String)> {
    let given = inputs(server).into_iter();
    given
        .filter_map(|(to, input)| match input {
            Input::Prompt(text) => Some((to, text)),
            _ => None,
        })
        .collect()
}

fn ada(hub: &Hub) -> Member {
    hub.thread("room").unwrap().0.members[0].clone()
}

fn waiting(hub: &Hub) -> usize {
    hub.thread("room").unwrap().0.round.len()
}

fn says(hub: &Hub, text: &str) {
    hub.send("room", &format!("@ada {text}"), text, &[], None)
        .unwrap();
}

fn answers(hub: &Hub, server: &Server) {
    let terminal = hub.thread(&ada(hub).session).unwrap().0.terminal;
    let reply = EventKind::Reply {
        text: "Booked".to_owned(),
        stop_reason: "end_turn".to_owned(),
    };
    server.with(|w| w.emit(&terminal, reply));
    until(|| waiting(hub) == 0);
}

fn stop_while(hub: &Hub, server: &Server, method: Method, terminal: Option<&str>) {
    let before = calls(server, method).len();
    server.hold(method, terminal);
    thread::scope(|s| {
        let turn = s.spawn(|| hub.take_turn("room"));
        until(|| calls(server, method).len() > before);
        let stopped = hub.cancel("room");
        server.release(method, terminal);
        turn.join().unwrap().unwrap();
        stopped.unwrap();
    });
}

#[test]
fn a_bot_whose_agent_stopped_starts_again_and_answers_its_next_turn() {
    let (hub, server) = exited("room-stopped");
    assert!(server.with(|w| w.terminals.contains_key("cooee-s1")));

    hub.take_turn("room").unwrap();
    let ada = hub.thread("room").unwrap().0.members[0].clone();
    assert!(!ada.session.is_empty() && ada.session != "s1", "{ada:?}");
    assert_eq!(ada.heard, 1);
    assert!(hub.thread("s1").unwrap().0.closed);
    answers(&hub, &server);
    let room = hub.slice("room", None, 50, 0).unwrap();
    assert!(room.items.iter().any(|i| {
        i.speaker == "ada" && matches!(&i.body, Body::Agent { text, .. } if text == "Booked")
    }));
}

#[test]
fn a_message_the_agent_took_before_it_stopped_is_not_given_to_a_new_one() {
    let dir = scratch("room-stopped-took");
    let meta = json!({ "room": "room", "profile": "ada", "handover": "You moved here." });
    stored(&dir, "s1", &meta, &[]);
    let (hub, server) = seated(&dir);
    let blocked = dir.join("data/threads/s1.json.tmp");
    server.handle(Method::Send, move |w, _| {
        fs::create_dir_all(&blocked).unwrap();
        w.exit("cooee-s1", 1)?;
        Ok(json!({}))
    });
    hub.take_turn("room").unwrap();
    assert!(dir.join("data/threads/s1.json.tmp").is_dir());
    let given = inputs(&server);
    assert!(
        matches!(given.as_slice(), [(to, Input::Prompt(_))] if to == "cooee-s1"),
        "{given:?}"
    );
    assert_eq!(calls(&server, Method::Run).len(), 0);
    until(|| waiting(&hub) == 0);
    fs::remove_dir(dir.join("data/threads/s1.json.tmp")).unwrap();
    server.answer(Method::Send, json!({}));
    says(&hub, "and a car");
    until(|| ada(&hub).session != "s1");
    let given = prompts(&server);
    let [_, (_, next)] = given.as_slice() else {
        panic!("{given:?}");
    };
    assert!(
        next.contains("and a car") && !next.contains("red hotel"),
        "{next}"
    );
}

#[test]
fn a_new_agent_whose_message_isnt_saved_keeps_its_seat_and_gets_it_once() {
    let dir = scratch("room-stopped-unsaved");
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    server.with(|w| w.exit("cooee-s1", 1)).unwrap();
    until(|| hub.thread("s1").unwrap().1.state == "ended");
    let threads = dir.join("data/threads");
    server.hold(Method::Run, None);
    thread::scope(|s| {
        let turn = s.spawn(|| hub.take_turn("room"));
        until(|| calls(&server, Method::Run).len() == 1);
        let run = calls(&server, Method::Run).remove(0);
        let id = run["name"].as_str().unwrap().trim_start_matches("cooee-");
        "You moved here.".clone_into(&mut lock(&hub.live(id).unwrap()).meta.handover);
        let blocked = threads.join(format!("{id}.json.tmp"));
        server.handle(Method::Send, move |_, _| {
            fs::create_dir_all(&blocked).unwrap();
            Ok(json!({}))
        });
        server.release(Method::Run, None);
        turn.join().unwrap().unwrap();
    });
    let new = ada(&hub);
    assert!(new.session != "s1" && new.heard == 1, "{new:?}");
    fs::remove_dir(threads.join(format!("{}.json.tmp", new.session))).unwrap();
    server.answer(Method::Send, json!({}));
    answers(&hub, &server);
    says(&hub, "and a car");
    until(|| ada(&hub).heard > 1);
    assert_eq!(ada(&hub).session, new.session);
    let given = prompts(&server);
    let hotels = given.iter().filter(|(_, text)| text.contains("red hotel"));
    assert_eq!((given.len(), hotels.count()), (2, 1), "{given:?}");
}

#[test]
fn a_new_agent_that_may_have_missed_its_message_leaves_answered_ones_out() {
    let dir = scratch("room-stopped-unsure");
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    hub.take_turn("room").unwrap();
    answers(&hub, &server);
    server.with(|w| w.exit("cooee-s1", 1)).unwrap();
    until(|| hub.thread("s1").unwrap().1.state == "ended");
    server.fail(Method::Send, RpcError::new(ErrorCode::Internal, "stuck"));
    says(&hub, "and a car");
    until(|| ada(&hub).session != "s1");
    hub.watch(now() + 6_000);
    assert_eq!((ada(&hub).heard, ada(&hub).session.as_str()), (1, ""));
    server.answer(Method::Send, json!({}));
    says(&hub, "and a train");
    until(|| !ada(&hub).session.is_empty());
    let given = prompts(&server);
    let last = &given.last().unwrap().1;
    assert!(
        last.contains("and a car") && last.contains("and a train"),
        "{last}"
    );
    assert!(!last.contains("red hotel"), "{last}");
}

#[test]
fn a_restart_that_fails_after_stop_leaves_the_next_turn_alone() {
    let (hub, server) = exited("room-stopped-fails");
    hub.cancel("room").unwrap();
    let failed = AtomicBool::new(false);
    server.handle(Method::Run, move |w, p| {
        if failed.swap(true, Ordering::Relaxed) {
            return runs(w, p);
        }
        Err(RpcError::new(ErrorCode::Internal, "no room"))
    });
    server.hold(Method::Run, None);
    says(&hub, "and a car");
    until(|| calls(&server, Method::Run).len() == 1);
    hub.cancel("room").unwrap();
    says(&hub, "and a train");
    server.release(Method::Run, None);
    until(|| ada(&hub).session != "s1" || waiting(&hub) == 0);
    let given = prompts(&server);
    let [(_, text)] = given.as_slice() else {
        panic!("{given:?}");
    };
    assert!(text.contains("and a train"), "{text}");
    assert_eq!(waiting(&hub), 1);
    let room = hub.slice("room", None, 50, 0).unwrap();
    assert!(!format!("{:?}", room.items).contains("couldn’t reply"));
}

#[test]
fn a_late_failure_of_the_old_agent_leaves_its_replacements_turn_alone() {
    let (hub, server) = exited("room-stopped-late");
    server.hold(Method::Run, None);
    thread::scope(|s| {
        let turn = s.spawn(|| hub.take_turn("room"));
        until(|| calls(&server, Method::Run).len() == 1);
        hub.apply(event("s1", 1_000, state("error", Some("late"))));
        server.release(Method::Run, None);
        turn.join().unwrap().unwrap();
    });
    assert_eq!((ada(&hub).heard, waiting(&hub)), (1, 1));
    answers(&hub, &server);
}

#[test]
fn stop_before_a_message_goes_out_keeps_it_from_the_agent_until_the_next_turn() {
    let dir = scratch("room-stop-working");
    member(&dir, &[]);
    let (hub, server) = seated(&dir);
    stop_while(&hub, &server, Method::State, Some("cooee-s1"));
    assert_eq!(prompts(&server), []);
    assert_eq!((ada(&hub).heard, ada(&hub).session.as_str()), (0, "s1"));
    says(&hub, "and a car");
    until(|| ada(&hub).heard == 2);
    let given = prompts(&server);
    let [(to, text)] = given.as_slice() else {
        panic!("{given:?}");
    };
    assert_eq!(to, "cooee-s1");
    assert!(text.contains("red hotel") && text.contains("and a car"));
}

#[test]
fn stop_before_a_new_agent_is_given_its_message_closes_it() {
    let (hub, server) = exited("room-stopped-working");
    stop_while(&hub, &server, Method::State, None);
    assert_eq!(prompts(&server), []);
    assert_eq!((ada(&hub).heard, ada(&hub).session.as_str()), (0, "s1"));
    assert_eq!(calls(&server, Method::Kill).len(), 1);
}

#[test]
fn stop_while_a_stopped_bot_starts_again_stops_the_new_agent() {
    let (hub, server) = exited("room-stopped-stop");
    stop_while(&hub, &server, Method::Send, None);
    let ada = hub.thread("room").unwrap().0.members[0].clone();
    assert_ne!(ada.session, "s1");
    let new = hub.thread(&ada.session).unwrap().0.terminal;
    let given = inputs(&server);
    assert!(
        matches!(given.as_slice(), [(a, Input::Prompt(_)), (b, Input::Cancel)] if *a == new && *b == new),
        "{given:?}"
    );
}

#[test]
fn stop_before_a_stopped_bot_starts_again_starts_nothing_and_its_next_turn_goes_on() {
    let (hub, server) = exited("room-stopped-early");
    stop_while(&hub, &server, Method::Get, Some("cooee-s1"));
    assert_eq!(calls(&server, Method::Run).len(), 0);
    hub.send("room", "@ada and a car", "r2", &[], None).unwrap();
    let ada = || hub.thread("room").unwrap().0.members[0].clone();
    until(|| ada().heard == 2);
    let new = hub.thread(&ada().session).unwrap().0.terminal;
    let given: Vec<_> = inputs(&server)
        .into_iter()
        .filter(|(to, _)| *to == new)
        .collect();
    let [(_, Input::Prompt(prompt))] = given.as_slice() else {
        panic!("{given:?}");
    };
    assert!(prompt.contains("red hotel") && prompt.contains("and a car"));
}

mod late;
mod owned;
mod told;
mod waits;
