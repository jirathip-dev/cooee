use std::fs;

use cooee_core::{
    Body, Item,
    api::{Created, Slice},
    mcp,
    shed_proto::{EventKind, Method, Reported},
};
use serde_json::{Value, json};

use crate::{
    support::{Cooee, FakeShed},
    threads::{chat, create, eventually, item, page, yours},
};

fn reports(shed: &FakeShed, id: &str, state: &str, note: Option<&str>) {
    let name = shed.newest(id);
    let report = Reported {
        state: state.to_owned(),
        note: note.map(str::to_owned),
        ..Reported::default()
    };
    shed.with(|w| w.emit(&name, EventKind::State(Box::new(report))));
}

fn retry(cooee: &Cooee, id: &str) {
    let r = cooee.send("POST", &format!("/threads/{id}/retry"), &[], &json!({}));
    assert_eq!(r.status, 200, "{}", r.text());
}

fn sent(shed: &FakeShed, id: &str) -> Vec<Value> {
    let texts = shed
        .prompts(id)
        .into_iter()
        .map(|p| p.get("text").cloned().unwrap_or_default());
    texts.collect()
}

fn owners(s: &Slice) -> usize {
    let mine = |i: &&Item| matches!(i.body, Body::You { .. });
    s.items.iter().filter(mine).count()
}

#[test]
fn retry_sends_the_last_message_again_after_a_failed_turn_and_keeps_one_bubble() {
    let (cooee, shed) = chat("api-answers-retry");
    let id = create(&cooee, "plan it");
    item(&cooee, &id, |i| yours(i, "plan it"));
    eventually(|| sent(&shed, &id).len() == 1);
    retry(&cooee, &id);
    assert_eq!(sent(&shed, &id).len(), 1, "a working turn isn't sent again");
    reports(&shed, &id, "error", Some("the network dropped"));
    eventually(|| page(&cooee, &id).turn.state == "error");
    retry(&cooee, &id);
    let sent = sent(&shed, &id);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1]);
    let after = page(&cooee, &id);
    assert_eq!((owners(&after), after.turn.note), (1, None));
    assert_ne!(after.turn.state, "error");
}

fn draws(cooee: &Cooee, id: &str, card: &Value) {
    let key = fs::read_to_string(cooee.data.join("mcp.key")).unwrap();
    let bearer = format!("Bearer {}", mcp::token(&key, id));
    let ask = json!({ "thread": id, "server": { "tool": "show", "arguments": card } });
    let auth = [("Authorization", bearer.as_str())];
    let r = cooee.send("POST", "/mcp/agent/chief", &auth, &ask);
    assert_eq!(r.status, 200, "{}", r.text());
}

#[test]
fn the_owner_answers_a_bots_own_card_once_and_the_bot_hears_it() {
    let (cooee, shed) = chat("api-answers-act");
    let _: Value = cooee.post("/personas", &json!({ "name": "Ada", "agent": "fake-acp" }));
    let start = json!({ "agent": "fake-acp", "text": "book", "random_id": "b1", "profile": "ada" });
    let id = cooee.post::<_, Created>("/threads", &start).id;
    item(&cooee, &id, |i| yours(i, "book"));
    let card = json!({ "kind": "choice", "question": "Which ferry?",
        "options": [{ "value": "fast", "label": "9:20 fast" }, { "value": "slow", "label": "9:45 slow" }] });
    draws(&cooee, &id, &card);
    let card = item(&cooee, &id, |i| matches!(i.body, Body::Card(_)));
    shed.reply(&id, "Pick one.");
    reports(&shed, &id, "done", None);
    eventually(|| page(&cooee, &id).turn.state == "done");
    let act = |choice: &str| {
        let answer = json!({ "kind": "choice", "choice": choice });
        let body = json!({ "item": card.id, "answer": answer });
        cooee.send("POST", &format!("/threads/{id}/act"), &[], &body)
    };
    assert_eq!(act("boat").status, 400, "not one of its options");
    let r = act("fast");
    assert_eq!(r.status, 200, "{}", r.text());
    let answered = item(&cooee, &id, |i| i.id == card.id && *i != card);
    assert!(
        matches!(&answered.body, Body::Card(r) if r.sent.as_ref().is_some_and(|s| s.line == "9:20 fast"))
    );
    assert_eq!(act("slow").status, 400, "it has its answer");
    let told = |t: &Value| {
        t.as_str()
            .is_some_and(|t| t.contains("The owner answered your card") && t.contains("fast"))
    };
    eventually(|| sent(&shed, &id).last().is_some_and(told));
    assert_eq!(owners(&page(&cooee, &id)), 1);
    reports(&shed, &id, "limited", Some("15:00"));
    eventually(|| page(&cooee, &id).turn.state == "limited");
    let before = sent(&shed, &id).len();
    retry(&cooee, &id);
    let after = sent(&shed, &id);
    assert_eq!(after.len(), before + 1);
    assert!(
        after.last().is_some_and(told),
        "the answer goes again: {after:?}"
    );
}

#[test]
fn retry_starts_a_stopped_agent_again_before_it_sends() {
    let (cooee, shed) = chat("api-answers-stopped");
    let id = create(&cooee, "still there?");
    item(&cooee, &id, |i| yours(i, "still there?"));
    let was = shed.newest(&id);
    shed.handle(Method::Get, |w, p| {
        let name = p["name"].as_str().unwrap_or_default();
        Ok(json!(w.terminal(name)?.clone()))
    });
    shed.with(|w| w.exit(&was, 1)).unwrap();
    eventually(|| page(&cooee, &id).turn.state == "ended");
    retry(&cooee, &id);
    let now = shed.newest(&id);
    assert_ne!(now, was, "a new agent");
    let sent = shed.seen().into_iter().any(|(m, p)| {
        m == Method::Send
            && p["name"] == now
            && p["text"]
                .as_str()
                .is_some_and(|t| t.contains("still there?"))
    });
    assert!(sent, "{:?}", shed.seen());
    assert_eq!(owners(&page(&cooee, &id)), 1);
}

#[test]
fn a_bot_sends_the_owner_a_file_and_the_app_reads_it_back() {
    let (cooee, _shed) = chat("api-answers-file");
    let id = create(&cooee, "write the plan");
    item(&cooee, &id, |i| yours(i, "write the plan"));
    let key = fs::read_to_string(cooee.data.join("mcp.key")).unwrap();
    let bearer = format!("Bearer {}", mcp::token(&key, &id));
    let auth = [("Authorization", bearer.as_str())];
    let send = |file: &Value| {
        let ask = json!({ "thread": id, "server": file });
        cooee.send("POST", "/mcp/agent/file", &auth, &ask)
    };
    let r =
        send(&json!({ "name": "../Friday plan.html", "title": "Friday plan", "data": "PHA+aGk=" }));
    assert_eq!(r.status, 200, "{}", r.text());
    let shown = item(&cooee, &id, |i| matches!(i.body, Body::File(_)));
    let Body::File(file) = shown.body else {
        panic!("not a file");
    };
    assert_eq!((file.title.as_str(), file.size), ("Friday plan", 5));
    let r = cooee.get(&format!("/threads/{id}/files/{}", file.name));
    assert_eq!((r.status, r.text().as_str()), (200, "<p>hi"));
    let home: cooee_core::api::Home = cooee.typed("/home");
    assert_eq!(home.threads[0].last, "Friday plan");
    let bad = [
        json!({ "name": "a.txt", "data": "" }),
        json!({ "name": "a.txt", "data": "%" }),
    ];
    for file in bad {
        assert_eq!(send(&file).status, 400);
    }
    let big = json!({ "name": "a.bin", "data": "AAAA".repeat((3 << 20) / 4) });
    assert_eq!(send(&big).status, 200, "larger than the other calls may be");
}
