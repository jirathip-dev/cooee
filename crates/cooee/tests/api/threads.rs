use std::{
    fs,
    sync::mpsc,
    time::{Duration, UNIX_EPOCH},
};

use cooee_core::{
    Body, Item, Summary,
    api::{Alive, Created, Home, Slice},
    history::Hit,
    shed_proto::{ErrorCode, Method, RpcError},
};
use serde_json::{Value, json};

use crate::{
    served,
    support::{Cooee, FakeShed, scratch, version},
};

/// `cooee serve` on a fake shed whose agents start.
pub fn chat(name: &str) -> (Cooee, FakeShed) {
    let (cooee, shed) = served(name, "");
    shed.acp();
    eventually(|| shed.seen().iter().any(|(m, _)| *m == Method::Events));
    (cooee, shed)
}

/// Starts a thread on `fake-acp` in the root's project with `text`.
pub fn create(cooee: &Cooee, text: &str) -> String {
    let folder = cooee.config.with_file_name("root/project");
    let random = format!("start-{text}");
    let new = json!({ "agent": "fake-acp", "folder": folder, "text": text, "random_id": random });
    let made: Created = cooee.post("/threads", &new);
    made.id
}

/// Waits until `f` holds (10 s at most).
pub fn eventually(mut f: impl FnMut() -> bool) {
    let (_tx, rx) = mpsc::channel::<()>();
    for _ in 0..200 {
        if f() {
            return;
        }
        rx.recv_timeout(Duration::from_millis(50)).ok();
    }
    panic!("never happened");
}

/// Thread `id`'s newest page.
pub fn page(cooee: &Cooee, id: &str) -> Slice {
    cooee.typed(&format!("/threads/{id}/messages"))
}

/// The item in thread `id` that `f` picks, once it is there.
pub fn item(cooee: &Cooee, id: &str, f: impl Fn(&Item) -> bool) -> Item {
    let mut found = None;
    eventually(|| {
        found = page(cooee, id).items.into_iter().find(|i| f(i));
        found.is_some()
    });
    found.unwrap()
}

/// Whether `i` is the owner's message `said`.
pub fn yours(i: &Item, said: &str) -> bool {
    matches!(&i.body, Body::You { text, .. } if text == said)
}

#[test]
fn a_started_thread_is_listed_on_home_and_its_page_holds_the_first_message() {
    let (cooee, shed) = chat("api-threads-start");
    let empty: Vec<Summary> = cooee.typed("/threads");
    assert_eq!(empty, []);
    let id = create(&cooee, "hello there");
    let list: Vec<Summary> = cooee.typed("/threads");
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(
        (list[0].id.as_str(), list[0].agent.as_str()),
        (id.as_str(), "fake-acp")
    );
    let home: Home = cooee.typed("/home");
    assert_eq!(home.threads.len(), 1);
    assert!(
        home.personas.iter().all(|p| p.unread == 0),
        "{:?}",
        home.personas
    );
    item(&cooee, &id, |i| yours(i, "hello there"));
    let prompts = shed.prompts(&id);
    assert!(
        prompts[0]["text"].as_str().unwrap().contains("hello there"),
        "{prompts:?}"
    );
}

#[test]
fn starting_again_with_the_same_random_id_adopts_the_first_thread() {
    let (cooee, _shed) = chat("api-threads-again");
    let first = create(&cooee, "once");
    assert_eq!(create(&cooee, "once"), first);
    let list: Vec<Summary> = cooee.typed("/threads");
    assert_eq!(list.len(), 1);
}

#[test]
fn the_newest_page_carries_its_cursor_as_an_etag_that_revalidates() {
    let (cooee, _shed) = chat("api-threads-etag");
    let id = create(&cooee, "tag me");
    item(&cooee, &id, |i| yours(i, "tag me"));
    let path = format!("/api/v1/threads/{id}/messages");
    let r = cooee.raw("GET", &path, &[("Cookie", &cooee.cookie)], b"");
    let page: Slice = r.typed();
    assert_eq!(
        r.header("etag"),
        Some(format!("\"{}\"", page.cursor).as_str())
    );
    let tag = format!("\"{}\"", page.cursor);
    let again = cooee.raw(
        "GET",
        &path,
        &[("Cookie", &cooee.cookie), ("If-None-Match", &tag)],
        b"",
    );
    assert_eq!(again.status, 304, "{}", again.head);
    let around: Slice = cooee.typed(&format!("/threads/{id}/messages?around=1&before=0&after=5"));
    assert_ne!(around.items, []);
}

#[test]
fn an_unknown_thread_is_not_found_everywhere() {
    let (cooee, _shed) = chat("api-threads-unknown");
    for path in [
        "/threads/nope/messages",
        "/threads/nope/alive",
        "/threads/nope/events",
    ] {
        let r = cooee.get(path);
        assert_eq!(r.status, 404, "{path}: {}", r.text());
    }
    let r = cooee.send("POST", "/threads/nope/title", &[], &json!({ "title": "x" }));
    assert_eq!(r.status, 404, "{}", r.text());
    assert_eq!(r.header("cooee-error"), Some("1"));
    let r = cooee.get("/threads/nope/files/a.png");
    assert_eq!(r.status, 404);
}

#[test]
fn a_chats_live_extras_are_typed() {
    let (cooee, shed) = chat("api-threads-alive");
    let id = create(&cooee, "are you there");
    item(&cooee, &id, |i| yours(i, "are you there"));
    let working: Alive = cooee.typed(&format!("/threads/{id}/alive"));
    shed.reply(&id, "I am.");
    item(
        &cooee,
        &id,
        |i| matches!(&i.body, Body::Agent { text, .. } if text == "I am."),
    );
    let after: Alive = cooee.typed(&format!("/threads/{id}/alive"));
    assert_ne!(working, after, "the working row goes when the turn ends");
}

#[test]
fn search_finds_a_message_by_its_words() {
    let (cooee, _shed) = chat("api-threads-search");
    let id = create(&cooee, "the purple elephant");
    item(&cooee, &id, |i| yours(i, "the purple elephant"));
    let mut hits: Vec<Hit> = Vec::new();
    eventually(|| {
        hits = cooee.typed("/search?q=purple%20elephant");
        !hits.is_empty()
    });
    assert_eq!(hits[0].thread, id);
    let scoped: Vec<Hit> = cooee.typed(&format!("/search?q=purple&thread={id}"));
    assert_eq!(scoped[0].item, hits[0].item);
    let other: Vec<Hit> = cooee.typed("/search?q=purple&thread=another");
    assert_eq!(other, []);
    assert_eq!(cooee.stranger().get("/search?q=purple").status, 401);
    let none: Vec<Hit> = cooee.typed("/search?q=giraffe");
    assert_eq!(none, []);
}

#[test]
fn a_first_message_saved_before_a_restart_is_sent_once_cooee_serves_again() {
    let dir = scratch("api-threads-first");
    let threads = dir.join("data/threads");
    fs::create_dir_all(&threads).unwrap();
    let first = json!({ "message": { "text": "book the hotel", "random_id": "r1" } });
    let thread = json!({ "id": "t1", "title": "book", "messages": [], "agent": "fake-acp",
        "terminal": "cooee-t1", "random_id": "r1", "first": first });
    let stored = json!({ "format": 2, "thread": thread });
    fs::write(threads.join("t1.json"), stored.to_string()).unwrap();
    let shed = FakeShed::start(&dir.join("shed"), version());
    shed.acp();
    shed.handle(Method::Get, |w, p| {
        let name = p["name"].as_str().unwrap_or_default();
        Ok(json!(w.terminal(name)?))
    });
    let cooee = Cooee::start(&dir, &shed.dir, "");
    item(&cooee, "t1", |i| yours(i, "book the hotel"));
    assert_eq!(shed.prompts("t1").len(), 1);
    assert!(page(&cooee, "t1").pending.is_none());
    let seen = shed.seen();
    let run = seen.iter().find(|(m, _)| *m == Method::Run).unwrap();
    assert_ne!(run.1["mcp_servers"], json!([]), "with cooee's own tools");
}

#[test]
fn a_bots_chat_started_twice_does_not_send_a_first_message_that_may_have_arrived_again() {
    let (cooee, shed) = chat("api-threads-twice");
    let _: Value = cooee.post("/personas", &json!({ "name": "Ada", "agent": "fake-acp" }));
    shed.handle(Method::Send, |_, _| {
        Err(RpcError::new(ErrorCode::Internal, "no answer"))
    });
    let start = json!({ "agent": "fake-acp", "text": "book", "random_id": "b1", "profile": "ada",
        "background": true });
    let id = cooee.post::<_, Created>("/threads", &start).id;
    eventually(|| page(&cooee, &id).turn.state == "unconnected");
    let again: Created = cooee.post("/threads", &start);
    assert_eq!(again.id, id);
    let shown = page(&cooee, &id);
    assert_eq!(shown.pending.unwrap().text, "book");
    assert_eq!(shown.turn.state, "unconnected");
    assert_eq!(shed.prompts(&id).len(), 1);
}

#[test]
fn an_ask_before_the_page_comes_with_it_also_when_this_version_cannot_read_it() {
    let now = cooee_core::clock::now().duration_since(UNIX_EPOCH);
    let now = u64::try_from(now.unwrap().as_millis()).unwrap();
    let config = |id: u64| {
        json!({ "id": id, "at": now, "kind": "approval", "tool": "config", "form": "config",
            "options": [], "detail": "+a" })
    };
    let mut unreadable = config(1);
    unreadable["waits"] = true.into();
    unreadable["card"] = json!({ "kind": "retina", "item": 1 });
    let mut over = unreadable.clone();
    over["waits"] = false.into();
    let kind = json!({ "id": 1, "at": now, "kind": "retina", "waits": true });
    let note = |id: u64| json!({ "id": id, "at": now, "kind": "note", "text": "hi" });
    let dir = scratch("api-threads-waiting");
    let threads = dir.join("data/threads");
    fs::create_dir_all(&threads).unwrap();
    let cases = [
        ("known", [config(1), note(2), note(3)], Some(1)),
        (
            "unreadable",
            [unreadable.clone(), note(2), note(3)],
            Some(1),
        ),
        ("kind", [kind, note(2), note(3)], Some(1)),
        ("both", [unreadable, config(2), note(3)], Some(2)),
        ("over", [over, note(2), note(3)], None),
    ];
    for (id, items, _) in &cases {
        let thread = json!({ "id": id, "title": id, "messages": [], "terminal": id });
        let stored = json!({ "format": 2, "thread": thread });
        fs::write(threads.join(format!("{id}.json")), stored.to_string()).unwrap();
        let lines = items.each_ref().map(|i| i.to_string() + "\n").concat();
        fs::write(threads.join(format!("{id}.jsonl")), lines).unwrap();
    }
    let shed = FakeShed::start(&dir.join("shed"), version());
    let cooee = Cooee::start(&dir, &shed.dir, "");
    for (id, _, waits) in cases {
        for query in ["before=1", "around=3&before=0"] {
            let page: Slice = cooee.typed(&format!("/threads/{id}/messages?{query}"));
            assert_eq!((page.items.len(), page.skipped_before), (1, 2), "{id}");
            assert_eq!(page.waiting.map(|w| w.id), waits, "{id} {query}");
        }
    }
}
