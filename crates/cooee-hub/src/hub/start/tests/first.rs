use std::{fs, path::Path, sync::Arc};

use cooee_core::{
    Body, First, Queued, Shed, Store, Thread,
    logins::Logins,
    shed_proto::{ErrorCode, EventKind, Method, Reported, RpcError, RunParams},
};
use serde_json::{Value, json};
use shed_client::fake::Server;

use super::super::super::tests::{hub, hub_on, scratch, until};
use super::super::*;

const NAME: &str = "cooee-t";
const PROMPT: &str = "You are Scout.\n\nbook the hotel";

fn shed() -> Server {
    let server = Server::start().unwrap();
    server.answer(Method::Send, json!({}));
    server.answer(Method::Upload, json!({ "handle": "h", "size": 1 }));
    server.handle(Method::Run, |w, p| {
        let run: RunParams = serde_json::from_value(p).unwrap();
        let name = run.name.clone().unwrap();
        w.run(run)?;
        w.terminal(&name)?.session = serde_json::from_value(json!({ "id": "s" })).unwrap();
        w.write(&name, "shed: ACP session ready (s)");
        Ok(json!(w.terminal(&name)?))
    });
    server
}

fn terminal(server: &Server) {
    let run = RunParams {
        name: Some(NAME.to_owned()),
        acp: Some("x".to_owned()),
        ..RunParams::default()
    };
    server.with(|w| {
        w.run(run).unwrap();
        w.terminal(NAME).unwrap().session = serde_json::from_value(json!({ "id": "s" })).unwrap();
        w.write(NAME, "shed: ACP session ready (s)");
    });
}

fn working(server: &Server) {
    let working = Reported {
        state: "working".to_owned(),
        ..Reported::default()
    };
    server.with(|w| w.report(NAME, working)).unwrap();
}

fn left(dir: &Path, failed: Option<&str>) {
    left_after(dir, failed, &[]);
}

fn left_after(dir: &Path, failed: Option<&str>, tried: &[&str]) {
    let first = First {
        message: Queued {
            text: "book the hotel".to_owned(),
            random_id: "r1".to_owned(),
            ..Queued::default()
        },
        policy: None,
        tried: tried.iter().map(|&t| t.to_owned()).collect(),
        failed: failed.map(str::to_owned),
        ..First::default()
    };
    let thread = Thread {
        id: "t".to_owned(),
        agent: "x".to_owned(),
        terminal: NAME.to_owned(),
        random_id: "r1".to_owned(),
        first: Some(first),
        ..Thread::default()
    };
    let store = Store::open(&dir.join("data")).unwrap();
    store.save(&thread).unwrap();
}

fn serve(hub: &Hub, dir: &Path, server: &Server) {
    let shed = Shed::new(server.socket().parent());
    let providers = cooee_core::Providers::default();
    hub.launch_with(Logins::new(shed, providers, &dir.join("data")));
    hub.listening("http://127.0.0.1:1/api/v1".to_owned());
}

fn reopened(dir: &Path, server: &Server) -> Arc<Hub> {
    let hub = hub_on(dir, server);
    serve(&hub, dir, server);
    hub
}

fn took(server: &Server, prompt: &str) {
    let (prompt, agent) = (prompt.to_owned(), Vec::new());
    server.with(|w| w.emit(NAME, EventKind::Turn { prompt, agent }));
}

fn calls(server: &Server, method: Method) -> Vec<Value> {
    let seen = server.seen().into_iter();
    seen.filter(|(m, _)| *m == method).map(|(_, p)| p).collect()
}

fn said(hub: &Hub, id: &str) -> Vec<String> {
    let items = hub.slice(id, None, 50, 0).unwrap().items;
    let said = items.into_iter().filter_map(|i| match i.body {
        Body::You { text, .. } => Some(text),
        _ => None,
    });
    said.collect()
}

fn turn(hub: &Hub) -> (String, Option<String>) {
    let turn = hub.thread("t").unwrap().1;
    (turn.state, turn.note)
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

#[test]
fn a_restart_before_the_agent_connects_keeps_the_first_message_and_sends_it() {
    let (dir, later) = (scratch("first-kept"), scratch("first-kept-later"));
    let before = shed();
    let hub = hub_on(&dir, &before);
    before.hold(Method::Run, None);
    let files = [Upload {
        name: "cat.png".to_owned(),
        data: b"cat".to_vec(),
    }];
    let recipe = Recipe {
        policy: Some("deny".to_owned()),
        ..Recipe::default()
    };
    let first = ("book the hotel", "r1", files.as_slice());
    let id = hub.create_later(("x", "X"), Path::new(""), first, recipe);
    let id = id.unwrap();
    until(|| !calls(&before, Method::Run).is_empty());
    for kept in ["threads", "files"] {
        copy(&dir.join("data").join(kept), &later.join("data").join(kept));
    }

    let server = shed();
    let hub = hub_on(&later, &server);
    let shown = hub.slice(&id, None, 50, 0).unwrap();
    assert_eq!(shown.pending.unwrap().text, "book the hotel");
    assert_eq!(shown.turn.state, "connecting");
    hub.finish_starts();
    let shown = hub.slice(&id, None, 50, 0).unwrap();
    assert_eq!(
        (shown.turn.state.as_str(), shown.items.len()),
        ("connecting", 0)
    );
    assert_eq!(calls(&server, Method::Run).len(), 0, "no sign-ins yet");

    serve(&hub, &later, &server);
    until(|| said(&hub, &id) == ["book the hotel"]);
    until(|| hub.thread(&id).unwrap().1.state == "working");
    let run = calls(&server, Method::Run);
    assert_eq!((run.len(), &run[0]["policy"]), (1, &json!("deny")));
    let sent = calls(&server, Method::Send);
    assert_eq!((sent.len(), &sent[0]["attachments"]), (1, &json!(["h"])));
    assert!(hub.slice(&id, None, 50, 0).unwrap().pending.is_none());
    assert_eq!(hub.store.load(&id).unwrap().first, None);
    before.release(Method::Run, None);
}

#[test]
fn an_agent_that_came_up_while_cooee_was_down_gets_the_first_message_once() {
    let dir = scratch("first-up");
    left(&dir, None);
    let server = shed();
    terminal(&server);
    let hub = reopened(&dir, &server);
    until(|| said(&hub, "t") == ["book the hotel"]);
    assert_eq!(calls(&server, Method::Run).len(), 0, "it runs already");
    assert_eq!(calls(&server, Method::Send).len(), 1);
}

#[test]
fn an_agent_that_stopped_while_cooee_was_down_starts_again_with_the_first_message() {
    let dir = scratch("first-stopped");
    left(&dir, None);
    let server = shed();
    terminal(&server);
    server.with(|w| w.exit(NAME, 1)).unwrap();
    let hub = reopened(&dir, &server);
    until(|| said(&hub, "t") == ["book the hotel"]);
    assert_eq!(calls(&server, Method::Run).len(), 1);
}

#[test]
fn a_first_message_the_agent_took_before_the_restart_is_shown_and_not_sent_again() {
    let dir = scratch("first-took");
    left_after(&dir, None, &[PROMPT]);
    let server = shed();
    terminal(&server);
    working(&server);
    took(&server, PROMPT);
    let hub = reopened(&dir, &server);
    until(|| said(&hub, "t") == ["book the hotel"]);
    hub.finish_starts();
    assert_eq!(turn(&hub).0, "working");
    assert_eq!(calls(&server, Method::Send).len(), 0);
    assert_eq!(hub.store.load("t").unwrap().first, None);
}

#[test]
fn a_first_message_that_may_have_arrived_waits_for_retry() {
    let dir = scratch("first-unsure");
    left_after(&dir, None, &[PROMPT]);
    let server = shed();
    terminal(&server);
    working(&server);
    let hub = reopened(&dir, &server);
    until(|| turn(&hub).0 == "unconnected");
    assert!(turn(&hub).1.unwrap().contains("may not have reached"));
    assert_eq!(calls(&server, Method::Send).len(), 0);
    hub.retry("t", Recipe::default(), "X").unwrap();
    until(|| said(&hub, "t") == ["book the hotel"]);
    assert_eq!(calls(&server, Method::Send).len(), 1);
}

#[test]
fn a_failed_start_stays_failed_after_a_restart_and_retry_sends_its_message() {
    let dir = scratch("first-failed");
    let why = Some("X stopped: signed out".to_owned());
    left(&dir, why.as_deref());
    let server = shed();
    let hub = reopened(&dir, &server);
    hub.finish_starts();
    assert_eq!(turn(&hub), ("unconnected".to_owned(), why));
    assert_eq!(calls(&server, Method::Run).len(), 0);
    hub.retry("t", Recipe::default(), "X").unwrap();
    until(|| said(&hub, "t") == ["book the hotel"]);
}

#[test]
fn only_a_start_that_failed_with_shed_there_is_kept_as_failed() {
    let start = |hub: &Arc<Hub>| {
        let first = ("book the hotel", "r1", [].as_slice());
        let id = hub.create_later(("x", "X"), Path::new(""), first, Recipe::default());
        let id = id.unwrap();
        until(|| hub.thread(&id).unwrap().1.state == "unconnected");
        let shown = hub.thread(&id).unwrap().1.note;
        drop(lock(&hub.live(&id).unwrap()));
        (hub.store.load(&id).unwrap().first.unwrap().failed, shown)
    };
    let server = shed();
    let gone = RpcError::new(ErrorCode::SpawnFailed, "x is gone");
    server.fail(Method::Run, gone);
    let (kept, shown) = start(&hub_on(&scratch("first-refused"), &server));
    assert!(kept.is_some() && kept == shown, "{kept:?} {shown:?}");
    let (kept, shown) = start(&hub(&scratch("first-no-shed")));
    assert!(kept.is_none() && shown.is_some(), "{kept:?} {shown:?}");
}

#[test]
fn a_first_message_stored_just_before_the_restart_is_not_sent_again() {
    let dir = scratch("first-stored");
    left(&dir, None);
    let you = json!({ "id": 1, "at": 1, "seq": 1, "kind": "you", "text": "book the hotel", "random_id": "r1" });
    fs::write(dir.join("data/threads/t.jsonl"), format!("{you}\n")).unwrap();
    let server = shed();
    terminal(&server);
    let hub = reopened(&dir, &server);
    assert_eq!(hub.store.load("t").unwrap().first, None);
    hub.finish_starts();
    assert_eq!(said(&hub, "t"), ["book the hotel"]);
    assert_eq!(calls(&server, Method::Send).len(), 0);
}

#[test]
fn a_start_sent_again_fills_a_chat_that_lost_its_first_message() {
    let dir = scratch("first-lost");
    left(&dir, None);
    let store = Store::open(&dir.join("data")).unwrap();
    let mut lost = store.load("t").unwrap();
    lost.first = None;
    store.save(&lost).unwrap();
    let server = shed();
    let hub = reopened(&dir, &server);
    let first = ("book the hotel", "r1", [].as_slice());
    let id = hub.create_later(("x", "X"), Path::new(""), first, Recipe::default());
    assert_eq!(id.unwrap(), "t");
    until(|| said(&hub, "t") == ["book the hotel"]);
}

#[test]
fn a_chat_closed_before_its_start_finishes_starts_nothing() {
    let dir = scratch("first-closed");
    left(&dir, None);
    let server = shed();
    let hub = hub_on(&dir, &server);
    lock(&hub.live("t").unwrap()).meta.closed = true;
    serve(&hub, &dir, &server);
    hub.finish_starts();
    until(|| turn(&hub).0.is_empty());
    hub.retry("t", Recipe::default(), "X").unwrap();
    assert_eq!(turn(&hub), (String::new(), None));
    assert_eq!(calls(&server, Method::Run).len(), 0);
}

mod held;
mod sure;
mod tried;
