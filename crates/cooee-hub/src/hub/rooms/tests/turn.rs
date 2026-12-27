use std::{fs, path::Path};

use cooee_core::shed_proto::{ErrorCode, EventKind, Method, RpcError, RunParams};
use cooee_core::{Body, Change, Chat};
use serde_json::{Value, json};
use shed_client::fake::World;

use super::super::super::tests::{event, followed, hub, hub_on, scratch, state};
use super::super::super::*;

fn stored(dir: &Path, id: &str, extra: &Value, lines: &[Value]) {
    let mut thread =
        json!({ "id": id, "title": id, "messages": [], "terminal": format!("cooee-{id}") });
    let extra = extra.as_object().unwrap().clone();
    thread.as_object_mut().unwrap().extend(extra);
    let meta = json!({ "format": 1, "thread": thread });
    let threads = dir.join("data/threads");
    fs::write(threads.join(format!("{id}.json")), meta.to_string()).unwrap();
    let lines: Vec<String> = lines.iter().map(|l| l.to_string() + "\n").collect();
    fs::write(threads.join(format!("{id}.jsonl")), lines.concat()).unwrap();
}

fn group(dir: &Path, lines: &[Value]) {
    let room = json!({ "kind": "room", "asked_at": now() - 9 * 60_000,
        "members": [{ "persona": "ada", "session": "s1" }, { "persona": "bo" }, { "persona": "cy" }],
        "round": [{ "member": "ada", "reason": "round" }] });
    stored(dir, "room", &room, lines);
}

fn option(id: &str, kind: &str) -> Value {
    json!({ "id": id, "name": id, "kind": kind })
}

fn ask(id: u64, at: u64) -> Value {
    json!({ "id": id, "at": at, "seq": id, "kind": "approval", "tool": "Edit src/lib.rs",
        "options": [option("allow", "allow_once"), option("reject", "reject_once")] })
}

fn member(dir: &Path, lines: &[Value]) {
    stored(
        dir,
        "s1",
        &json!({ "room": "room", "profile": "ada" }),
        lines,
    );
}

#[test]
fn a_file_sent_to_a_group_reaches_the_bot_and_a_failed_send_is_heard_again() {
    let dir = scratch("room-files");
    let you = json!({ "id": 1, "at": 1, "speaker": "owner", "kind": "you", "text": "what is this?",
        "random_id": "r", "files": ["17-0-cat.png"] });
    group(&dir, &[you]);
    member(&dir, &[]);
    fs::create_dir_all(dir.join("data/files/room")).unwrap();
    fs::write(dir.join("data/files/room/17-0-cat.png"), "meow").unwrap();
    let (hub, server) = followed("cooee-s1", &dir);
    server.answer(Method::Upload, json!({ "handle": "h1", "size": 4 }));
    server.fail(Method::Send, RpcError::new(ErrorCode::NoLink, "down"));
    let heard = || hub.thread("room").unwrap().0.members[0].heard;
    hub.take_turn("room").unwrap();
    assert_eq!(heard(), 0);

    let live = hub.live("room").unwrap();
    let ada = cooee_core::RoomTurn::new("ada".into(), cooee_core::Reason::Round);
    lock(&live).meta.round = vec![ada];
    server.answer(Method::Send, json!({}));
    hub.take_turn("room").unwrap();
    assert!(heard() >= 1);
    let seen = server.seen();
    let last = |method| seen.iter().rfind(|(m, _)| *m == method).unwrap().1.clone();
    assert_eq!(last(Method::Upload)["file"], "cat.png");
    let sent = last(Method::Send);
    let said = "[Owner]: what is this?\\n(attached: cat.png)";
    assert!(sent["text"].as_str().unwrap().contains(said), "{sent}");
    assert_eq!(sent["attachments"], json!(["h1"]));
}

#[test]
fn a_question_open_before_a_restart_still_blocks_its_group() {
    still_blocks("room-asks-restart", ask);
    still_blocks("room-newer-asks-restart", newer::newer);
    still_blocks("room-newer-kinds-restart", newer::kind);
}

fn still_blocks(name: &str, ask: fn(u64, u64) -> Value) {
    let dir = scratch(name);
    group(&dir, &[]);
    let you = json!({ "id": 2, "at": 2, "kind": "you", "text": "go", "random_id": "r" });
    let note = json!({ "id": 4, "at": now(), "kind": "note", "text": "on another account" });
    member(&dir, &[ask(1, 1), you, ask(3, now() - 8 * 60_000), note]);
    let hub = hub(&dir);
    let state = |hub: &Hub| {
        hub.list()
            .into_iter()
            .find(|r| r.id == "room")
            .unwrap()
            .state
    };
    assert_eq!(state(&hub), "blocked");
    let asks = hub.slice("room", None, 50, 0).unwrap().asks;
    assert_eq!(asks.len(), 1, "an earlier turn's question is over");
    assert_eq!((asks[0].member.as_str(), asks[0].item.id), ("ada", 3));
    hub.watch(now() + 10 * 60_000);
    assert_eq!(hub.thread("room").unwrap().0.round.len(), 1);

    hub.member("room", "ada", true, None).ok();
    assert_eq!(hub.slice("room", None, 50, 0).unwrap().asks.len(), 0);
    let live = hub.live("room").unwrap();
    let l = lock(&live);
    assert_eq!(l.asks.paused, 0);
    assert!(
        l.meta.asked_at >= now() - 2 * 60_000,
        "the wait moved the deadline"
    );
}

#[test]
fn a_bot_taken_out_while_it_starts_has_its_new_session_closed() {
    let dir = scratch("room-left-starting");
    group(&dir, &[]);
    member(&dir, &[]);
    let (hub, server) = followed("cooee-s1", &dir);
    server.answer(Method::Kill, json!({}));
    hub.started("room", ("gone", 0), Ok("s1".to_owned()))
        .unwrap();
    assert!(hub.thread("s1").unwrap().0.closed);
}

#[test]
fn a_chat_that_cant_be_read_is_left_out_and_the_rest_open() {
    let dir = scratch("unreadable");
    group(&dir, &[]);
    member(&dir, &[]);
    fs::write(dir.join("data/threads/broken.json"), "{ not json").unwrap();
    let hub = hub(&dir);
    assert!(hub.thread("room").is_ok() && hub.thread("s1").is_ok());
    assert!(matches!(hub.thread("broken"), Err(HubError::NoThread(_))));
    assert!(dir.join("data/threads/broken.json").exists());
}

#[test]
fn a_bot_whose_agent_is_gone_gives_up_its_question_and_its_turn() {
    let dir = scratch("room-gone");
    group(&dir, &[]);
    let you = json!({ "id": 1, "at": 1, "kind": "you", "text": "go", "random_id": "r" });
    member(&dir, &[you, ask(2, now())]);
    let server = shed_client::fake::Server::start().unwrap();
    let hub = hub_on(&dir, &server);
    let slice = hub.slice("room", None, 50, 0).unwrap();
    assert!(slice.asks.is_empty() && slice.taking.is_none());
    assert_eq!(slice.turn.state, "done");
    let said = format!("{:?}", slice.items);
    assert!(
        said.contains("ada couldn’t reply. The agent stopped."),
        "{said}"
    );
}

#[test]
fn a_bot_that_fails_takes_its_question_with_it() {
    let dir = scratch("room-failed-asking");
    group(&dir, &[]);
    let you = json!({ "id": 1, "at": 1, "kind": "you", "text": "go", "random_id": "r" });
    member(&dir, &[you, ask(2, now())]);
    let hub = hub(&dir);
    assert_eq!(hub.slice("room", None, 50, 0).unwrap().asks.len(), 1);
    let mut mac = hub.listen("desk", None);
    hub.apply(event("s1", 3, state("working", None)));
    hub.apply(event("s1", 4, state("error", Some("the network dropped"))));
    let told = std::iter::from_fn(|| mac.rx.try_recv().ok());
    let said = told.filter_map(|t| match t.event {
        cooee_core::api::StreamEvent::Alert(a) => Some((a.title, a.thread)),
        _ => None,
    });
    let once = ("room · ada couldn’t reply".to_owned(), "room".to_owned());
    assert_eq!(said.collect::<Vec<_>>(), [once], "one failure, one alert");
    let slice = hub.slice("room", None, 50, 0).unwrap();
    assert!(slice.asks.is_empty() && slice.taking.is_none());
    let card = hub.slice("s1", None, 50, 0).unwrap().items.remove(1);
    assert!(!card.waits(), "{card:?}");
}

#[test]
fn a_group_bots_ask_opens_the_group_and_is_answered_on_its_own_card() {
    let dir = scratch("room-ask-push");
    let said = |id: u64| json!({ "id": id, "at": id, "kind": "you", "text": "go", "random_id": id.to_string() });
    group(&dir, &[said(1), said(2), said(3)]);
    member(&dir, &[said(1), ask(2, now())]);
    let hub = hub(&dir);
    let meta = hub.thread("s1").unwrap().0;
    let card = hub.slice("s1", None, 50, 0).unwrap().items.remove(1);
    let change = Change::Item(card);
    let who = || "Ada".to_owned();
    let note = crate::push::note(&meta, &Chat::default(), &change, "working", who, 0);
    let note = hub.routed(&meta, rooms::Whose::Unknown, note.unwrap());
    let note = note.unwrap();
    let asks = note.ask.as_ref().unwrap();
    assert_eq!((note.thread(), note.item), (Some("room"), 3));
    assert_eq!((asks.session.as_str(), asks.item), ("s1", 2));
}

fn asking(name: &str) -> std::path::PathBuf {
    let dir = scratch(name);
    group(&dir, &[]);
    let you = json!({ "id": 1, "at": 1, "kind": "you", "text": "go", "random_id": "r" });
    member(&dir, &[you, ask(2, now())]);
    dir
}

fn blocked(hub: &Hub) -> bool {
    let slice = hub.slice("room", None, 50, 0).unwrap();
    slice.turn.state == "blocked" || !slice.asks.is_empty()
}

#[test]
fn an_answer_that_fails_after_the_turn_ended_leaves_no_question_open() {
    let dir = asking("room-late-tap");
    let (hub, _server) = followed("cooee-s1", &dir);
    let live = hub.live("s1").unwrap();
    let tapped = lock(&live).chat.update(2, 0, |b| {
        if let Body::Approval { tapped, .. } = b {
            *tapped = Some("allow".to_owned());
        }
    });
    hub.apply(event("s1", 3, state("error", None)));
    let told = hub.shed_approve(&live, "cooee-s1", tapped.unwrap(), "allow");
    assert!(told.is_err() && !blocked(&hub));
    let late = hub_ask();
    hub.apply(event("s1", 4, late));
    assert!(!blocked(&hub), "a bot without the turn stops nobody");
}

fn hub_ask() -> cooee_core::shed_proto::EventKind {
    super::super::super::tests::ask("a9".into(), "ls".into(), Vec::new(), None)
}

#[test]
fn a_bot_found_done_after_missed_events_has_its_question_closed() {
    let dir = asking("room-found-done");
    let (hub, _server) = followed("cooee-s1", &dir);
    hub.reattach().unwrap();
    assert!(!blocked(&hub));
}

#[test]
fn a_group_message_is_given_again_only_when_the_bot_never_took_it() {
    let dir = scratch("room-unsure");
    let you = json!({ "id": 1, "at": 1, "speaker": "owner", "kind": "you", "text": "pay the invoice", "random_id": "r" });
    group(&dir, &[you]);
    member(&dir, &[]);
    let (hub, server) = followed("cooee-s1", &dir);
    server.fail(Method::Send, RpcError::new(ErrorCode::Internal, "stuck"));
    let ada = || hub.thread("room").unwrap().0.members[0].clone();
    let failed = || {
        let room = hub.slice("room", None, 50, 0).unwrap();
        format!("{:?}", room.items).contains("may not have reached")
    };
    hub.take_turn("room").unwrap();
    assert!(ada().heard >= 1 && !failed(), "the bot may be on it");
    hub.watch(now() + 6_000);
    assert!(failed());
    assert_eq!((ada().heard, ada().session.as_str()), (0, ""));
}

fn starts(hub: &Hub, server: &shed_client::fake::Server) {
    hub.set_starter(Box::new(|_, p| {
        let recipe = Recipe {
            profile: p.to_owned(),
            ..Recipe::default()
        };
        Ok(("x".to_owned(), std::path::PathBuf::new(), recipe))
    }));
    server.handle(Method::Run, runs);
}

fn runs(w: &mut World, p: Value) -> Result<Value, RpcError> {
    let run: RunParams = serde_json::from_value(p).unwrap();
    let name = run.name.clone().unwrap();
    w.run(run)?;
    let session = json!({ "id": "s" });
    w.terminal(&name)?.session = serde_json::from_value(session).unwrap();
    w.write(&name, "shed: ACP session ready (s)");
    Ok(json!(w.terminal(&name)?))
}

fn first_turn(name: &str, took: bool) {
    let dir = scratch(&format!("room-first-{name}"));
    let you = json!({ "id": 1, "at": 1, "speaker": "owner", "kind": "you", "text": "book the red hotel", "random_id": "r" });
    let turn = json!([{ "member": "ada", "reason": "round" }]);
    let room = json!({ "kind": "room", "asked_at": now(), "members": [{ "persona": "ada" }], "round": turn });
    stored(&dir, "room", &room, &[you]);
    let server = shed_client::fake::Server::start().unwrap();
    let hub = hub_on(&dir, &server);
    starts(&hub, &server);
    server.fail(Method::Send, RpcError::new(ErrorCode::Internal, "stuck"));
    hub.take_turn("room").unwrap();
    let ada = || hub.thread("room").unwrap().0.members[0].clone();
    let sent = server.seen();
    let sent = sent.iter().rfind(|(m, _)| *m == Method::Send).unwrap();
    let text = sent.1["text"]
        .as_str()
        .unwrap()
        .trim_start_matches('\u{1e}');
    let prompt: Value = serde_json::from_str(text.trim()).unwrap();
    let id = ada().session;
    assert!(!id.is_empty() && ada().heard == 1, "the bot may be on it");
    if took {
        let prompt = prompt["prompt"].as_str().unwrap().to_owned();
        let agent = Vec::new();
        hub.apply(event(&id, 1_000, EventKind::Turn { prompt, agent }));
        hub.watch(now() + 6_000);
        assert_eq!((ada().heard, ada().session), (1, id));
    } else {
        hub.watch(now() + 6_000);
        assert_eq!((ada().heard, ada().session.as_str()), (0, ""));
        assert!(hub.thread(&id).unwrap().0.closed, "nobody waits for it");
    }
}

#[test]
fn a_bots_first_group_message_is_given_again_only_when_it_never_took_it() {
    first_turn("took", true);
    first_turn("lost", false);
}

mod newer;
mod stopped;
