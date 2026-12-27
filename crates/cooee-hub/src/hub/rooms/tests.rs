use std::fs;

use cooee_core::api::StreamEvent;
use cooee_core::shed_proto::{ApprovalOption, EventKind};
use cooee_core::{Body, Reason, RoomTurn, Thread};
use serde_json::json;

use super::super::tests::{ask, event, hub, scratch, state};
use super::super::*;

fn starting(dir: &std::path::Path) -> std::sync::Arc<Hub> {
    let hub = hub(dir);
    hub.set_starter(Box::new(|_, _| {
        loop {
            std::thread::park();
        }
    }));
    hub
}

#[test]
fn a_rooms_row_names_its_last_speaker() {
    let dir = scratch("speaker");
    let threads = dir.join("data/threads");
    let room = json!({ "format": 1, "thread": { "id": "room", "title": "Kestrel", "messages": [], "kind": "room",
        "members": [{ "persona": "ada" }, { "persona": "bo" }] } });
    fs::write(threads.join("room.json"), room.to_string()).unwrap();
    let line = |id: u64, speaker: &str, kind: &str| {
        json!({ "id": id, "at": id, "speaker": speaker, "kind": kind, "text": format!("line {id}"), "random_id": "r", "stop_reason": "end_turn" })
            .to_string()
    };
    fs::write(threads.join("room.jsonl"), line(1, "owner", "you") + "\n").unwrap();
    let chat = json!({ "format": 1, "thread": { "id": "chat", "title": "chat", "messages": [] } });
    fs::write(threads.join("chat.json"), chat.to_string()).unwrap();
    fs::write(threads.join("chat.jsonl"), line(1, "", "you") + "\n").unwrap();
    let last = |id: &str| {
        hub(&dir)
            .list()
            .into_iter()
            .find(|r| r.id == id)
            .unwrap()
            .last
    };
    assert_eq!(last("room"), "You: line 1");
    assert_eq!(last("chat"), "line 1");
    let lines = line(1, "owner", "you") + "\n" + &line(2, "ada", "agent") + "\n";
    fs::write(threads.join("room.jsonl"), lines).unwrap();
    assert_eq!(last("room"), "ada: line 2");
}

#[test]
fn a_rooms_turns_stop_at_the_deadline() {
    let dir = scratch("deadline");
    let t0 = now();
    let turn = |m: &str| json!({ "member": m, "reason": "round" });
    let meta = json!({ "format": 1, "thread": { "id": "room", "title": "room", "messages": [], "kind": "room",
        "members": [{ "persona": "ada" }, { "persona": "bo" }], "round": [turn("ada"), turn("bo")], "asked_at": t0 } });
    fs::write(dir.join("data/threads/room.json"), meta.to_string()).unwrap();
    fs::write(dir.join("data/threads/room.jsonl"), "").unwrap();
    let hub = hub(&dir);
    let round = |hub: &Hub| hub.thread("room").unwrap().0.round.len();
    hub.watch(t0 + rooms::DEADLINE - 1);
    assert_eq!(round(&hub), 2);
    let (_, mut rx) = hub.subscribe("room", "").unwrap();
    hub.watch(t0 + rooms::DEADLINE);
    assert_eq!(round(&hub), 0);
    let stop = rx.try_recv().unwrap();
    assert_eq!(
        (stop.event.name(), stop.event.data().unwrap()),
        ("room-stop", json!({ "reason": "deadline" }).to_string())
    );
    let note = rx.try_recv().unwrap().event.data().unwrap();
    assert!(note.contains("They stopped after 10 minutes"), "{note}");
    let state = rx.try_recv().unwrap().event;
    assert!(matches!(&state, StreamEvent::State(t) if t.state == "done"));
    hub.watch(t0 + 2 * rooms::DEADLINE);
    assert!(rx.try_recv().is_err());
}

fn approved(option: &str) -> EventKind {
    EventKind::Approved {
        option: option.into(),
        by: None,
        decision: None,
        reason: None,
    }
}

#[test]
fn a_members_ask_shows_in_its_room_and_pauses_its_deadline() {
    let dir = scratch("room-ask");
    let t0 = now();
    let turn = |m: &str| json!({ "member": m, "reason": "round" });
    let threads = dir.join("data/threads");
    let room = json!({ "format": 1, "thread": { "id": "room", "title": "room", "messages": [], "kind": "room",
        "members": [{ "persona": "ada", "session": "s1" }], "round": [turn("ada")], "asked_at": t0 - 9 * 60_000 } });
    fs::write(threads.join("room.json"), room.to_string()).unwrap();
    fs::write(threads.join("room.jsonl"), "").unwrap();
    let member = json!({ "format": 1, "thread": { "id": "s1", "title": "s1", "messages": [],
        "terminal": "cooee-s1", "room": "room", "profile": "ada" } });
    fs::write(threads.join("s1.json"), member.to_string()).unwrap();
    fs::write(threads.join("s1.jsonl"), "").unwrap();
    let hub = hub(&dir);
    let (_, mut rx) = hub.subscribe("room", "").unwrap();
    let option = ApprovalOption {
        id: "once".into(),
        name: "Allow once".into(),
        kind: "allow_once".into(),
    };
    let (tool, options) = ("fetch sec.gov".to_owned(), vec![option]);
    hub.apply(event("s1", 1, ask(String::new(), tool, options, None)));
    let ask = rx.try_recv().unwrap();
    let StreamEvent::RoomAsk(open) = &ask.event else {
        panic!("{ask:?}");
    };
    assert_eq!((open.member.as_str(), open.session.as_str()), ("ada", "s1"));
    let data: serde_json::Value = serde_json::from_str(&ask.event.data().unwrap()).unwrap();
    assert_eq!(data["item"]["tool"], "fetch sec.gov");
    let asks = |hub: &Hub| hub.slice("room", None, 50, 0).unwrap().asks.len();
    assert_eq!(asks(&hub), 1);
    let state = |hub: &Hub| {
        let row = hub.list().into_iter().find(|r| r.id == "room").unwrap();
        let slice = hub.slice("room", None, 50, 0).unwrap();
        assert_eq!(row.state, slice.turn.state);
        row.state
    };
    assert_eq!(state(&hub), "blocked");
    let waiting = rx.try_recv().unwrap().event;
    assert!(matches!(&waiting, StreamEvent::State(t) if t.state == "blocked"));
    let round = |hub: &Hub| hub.thread("room").unwrap().0.round.len();
    hub.watch(now() + rooms::DEADLINE);
    assert_eq!(round(&hub), 1, "the deadline waits while the ask is open");
    lock(&hub.live("room").unwrap()).asks.paused -= 5 * 60_000;
    hub.apply(event("s1", 2, approved("once")));
    let answered = rx.try_recv().unwrap().event.data().unwrap();
    assert!(answered.contains("✓ once"), "{answered}");
    assert_eq!(state(&hub), "working");
    assert_eq!(asks(&hub), 0);
    hub.watch(now() + 3 * 60_000);
    assert_eq!(round(&hub), 1, "five paused minutes moved the deadline on");
    hub.watch(now() + 6 * 60_000);
    assert_eq!(round(&hub), 0);
}

#[test]
fn a_room_says_who_is_replying_and_what_it_does() {
    let dir = scratch("room-doing");
    let threads = dir.join("data/threads");
    let turn = |m: &str| json!({ "member": m, "reason": "round" });
    let room = json!({ "format": 1, "thread": { "id": "room", "title": "room", "messages": [], "kind": "room",
        "members": [{ "persona": "ada", "session": "s1" }, { "persona": "bo" }], "round": [turn("ada"), turn("bo")], "asked_at": now() } });
    fs::write(threads.join("room.json"), room.to_string()).unwrap();
    fs::write(threads.join("room.jsonl"), "").unwrap();
    let member = json!({ "format": 1, "thread": { "id": "s1", "title": "s1", "messages": [],
        "terminal": "cooee-s1", "room": "room", "profile": "ada" } });
    fs::write(threads.join("s1.json"), member.to_string()).unwrap();
    fs::write(threads.join("s1.jsonl"), "").unwrap();
    let hub = starting(&dir);
    let taking = || hub.slice("room", None, 50, 0).unwrap().taking.unwrap();
    assert_eq!(taking(), RoomTurn::new("ada".into(), Reason::Round));
    let (_, mut rx) = hub.subscribe("room", "").unwrap();
    let doing = |thread: &str, member: &str, what: &str| {
        let meta = Thread {
            id: thread.into(),
            room: "room".into(),
            profile: member.into(),
            ..Thread::default()
        };
        hub.room_doing(&meta, what);
    };
    doing("s1", "ada", "Reading notes.md");
    doing("s1", "ada", "Reading notes.md");
    doing("s2", "bo", "Looking around");
    let told = rx.try_recv().unwrap().event;
    assert!(matches!(&told, StreamEvent::RoomTurn(t) if t.doing == "Reading notes.md"));
    assert!(rx.try_recv().is_err());
    assert_eq!(taking().doing, "Reading notes.md");
    let pass = Body::Agent {
        text: "[pass]".into(),
        stop_reason: "end_turn".into(),
    };
    let ada = hub.thread("s1").unwrap().0;
    let pass = rooms::Word::Reply(Box::new(pass));
    hub.told(&ada, rooms::Whose::Unknown, pass).unwrap();
    assert_eq!(taking(), RoomTurn::new("bo".into(), Reason::Round));
    hub.cancel("room").unwrap();
    let slice = hub.slice("room", None, 50, 0).unwrap();
    assert_eq!((slice.taking, slice.turn.state.as_str()), (None, ""));
    assert_eq!(slice.items.len(), 0);
}

#[test]
fn a_bot_that_fails_says_why_and_the_next_one_goes_on() {
    let dir = scratch("room-failed");
    let threads = dir.join("data/threads");
    let turn = |m: &str| json!({ "member": m, "reason": "round" });
    let room = json!({ "format": 1, "thread": { "id": "room", "title": "room", "messages": [], "kind": "room",
        "members": [{ "persona": "ada", "session": "s1" }, { "persona": "bo" }], "round": [turn("ada"), turn("bo")], "asked_at": now() } });
    fs::write(threads.join("room.json"), room.to_string()).unwrap();
    fs::write(threads.join("room.jsonl"), "").unwrap();
    let member = json!({ "format": 1, "thread": { "id": "s1", "title": "s1", "messages": [],
        "terminal": "cooee-s1", "room": "room", "profile": "ada" } });
    fs::write(threads.join("s1.json"), member.to_string()).unwrap();
    let asked = json!({ "id": 1, "at": 1, "kind": "you", "text": "hi", "random_id": "r" });
    fs::write(threads.join("s1.jsonl"), format!("{asked}\n")).unwrap();
    let hub = starting(&dir);
    hub.apply(event("s1", 1, state("working", None)));
    hub.apply(event("s1", 2, state("error", Some("the network dropped"))));
    let slice = hub.slice("room", None, 50, 0).unwrap();
    assert_eq!(slice.taking.unwrap().member, "bo");
    let Body::Note { text } = &slice.items[0].body else {
        panic!("{:?}", slice.items);
    };
    assert_eq!(text, "ada couldn’t reply. The network dropped.");
}

#[test]
fn taking_out_the_bot_that_has_the_turn_passes_it_on() {
    let dir = scratch("room-out");
    let threads = dir.join("data/threads");
    let turn = |m: &str| json!({ "member": m, "reason": "round" });
    let room = json!({ "format": 1, "thread": { "id": "room", "title": "room", "messages": [], "kind": "room",
        "members": [{ "persona": "ada" }, { "persona": "bo" }, { "persona": "cy" }], "round": [turn("ada"), turn("bo")], "asked_at": now() } });
    fs::write(threads.join("room.json"), room.to_string()).unwrap();
    fs::write(threads.join("room.jsonl"), "").unwrap();
    let hub = starting(&dir);
    let left = hub.member("room", "ada", true, None).unwrap();
    assert_eq!(left, ["bo", "cy"]);
    let slice = hub.slice("room", None, 50, 0).unwrap();
    assert_eq!(slice.taking.unwrap().member, "bo");
    let last = hub.member("room", "bo", true, None);
    assert!(matches!(last, Err(HubError::Refused(why)) if why.contains("at least 2")));
}

#[test]
fn only_a_stop_cancels_a_members_session_as_it_starts() {
    let dir = scratch("seated");
    let turn = |m: &str| json!({ "member": m, "reason": "round" });
    let room = |round: serde_json::Value| {
        json!({ "format": 1, "thread": { "id": "room", "title": "room", "messages": [],
        "kind": "room", "members": [{ "persona": "ada" }, { "persona": "bo" }], "round": round } })
    };
    let session = json!({ "format": 1, "thread": { "id": "s1", "title": "s1", "messages": [], "terminal": "cooee-s1" } });
    fs::write(dir.join("data/threads/s1.json"), session.to_string()).unwrap();
    fs::write(dir.join("data/threads/s1.jsonl"), "").unwrap();
    fs::write(dir.join("data/threads/room.jsonl"), "").unwrap();
    let seated = |hub: &Hub| hub.thread("room").unwrap().0.members[0].session.clone();

    fs::write(
        dir.join("data/threads/room.json"),
        room(json!([turn("bo")])).to_string(),
    )
    .unwrap();
    let hub = hub(&dir);
    hub.started("room", ("ada", 0), Ok("s1".to_owned()))
        .unwrap();
    assert_eq!(seated(&hub), "s1");

    fs::write(
        dir.join("data/threads/room.json"),
        room(json!([turn("ada"), turn("bo")])).to_string(),
    )
    .unwrap();
    let hub = self::hub(&dir);
    lock(&hub.live("room").unwrap()).giving = Some(Giving::default());
    hub.cancel("room").unwrap();
    let cancelled = hub.started("room", ("ada", 0), Ok("s1".to_owned()));
    assert!(matches!(cancelled, Err(HubError::Shed(_))), "{cancelled:?}");
    hub.started("room", ("ada", 0), Ok("s1".to_owned()))
        .unwrap();
}

mod turn;
