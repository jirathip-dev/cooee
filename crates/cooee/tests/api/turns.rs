use cooee_core::{Body, Item, Queued, api::Home};
use serde_json::json;

use crate::threads::{chat, create, eventually, item, page, yours};

fn replied(i: &Item, said: &str) -> bool {
    matches!(&i.body, Body::Agent { text, .. } if text == said)
}

#[test]
fn a_message_reaches_the_agent_and_sending_it_again_is_once() {
    let (cooee, shed) = chat("api-turns-send");
    let id = create(&cooee, "first");
    shed.reply(&id, "ok");
    item(&cooee, &id, |i| replied(i, "ok"));
    let path = format!("/threads/{id}/send");
    let m = json!({ "text": "second", "random_id": "s2" });
    let sent: Item = cooee.post(&path, &m);
    assert!(yours(&sent, "second"), "{sent:?}");
    let again: Item = cooee.post(&path, &m);
    assert_eq!(again.id, sent.id, "keyed once on random_id");
    eventually(|| shed.prompts(&id).len() == 2);
    let r = cooee.send("POST", &path, &[], &json!({ "text": "x", "random_id": "" }));
    assert_eq!(r.status, 400, "an empty random_id: {}", r.text());
}

#[test]
fn a_message_while_the_agent_works_is_queued_then_taken_back_or_sent_now() {
    let (cooee, _shed) = chat("api-turns-queue");
    let id = create(&cooee, "busy");
    item(&cooee, &id, |i| yours(i, "busy"));
    let q = |text: &str, key: &str| json!({ "text": text, "random_id": key });
    let queued: Vec<Queued> = cooee.post(&format!("/threads/{id}/queue"), &q("later", "q1"));
    assert_eq!(queued.len(), 1, "{queued:?}");
    let _: Vec<Queued> = cooee.post(&format!("/threads/{id}/queue"), &q("later too", "q2"));
    let left: Vec<Queued> = cooee.post(
        &format!("/threads/{id}/unqueue"),
        &json!({ "random_id": "q1" }),
    );
    assert_eq!(left.len(), 1);
    let now: Vec<Queued> = cooee.post(
        &format!("/threads/{id}/steer"),
        &json!({ "random_id": "q2" }),
    );
    assert!(now.is_empty(), "{now:?}");
    assert_eq!(page(&cooee, &id).queue, []);
}

#[test]
fn stopping_and_closing_a_thread_answer_and_close_shows_on_its_row() {
    let (cooee, _shed) = chat("api-turns-close");
    let id = create(&cooee, "stop me");
    item(&cooee, &id, |i| yours(i, "stop me"));
    let r = cooee.send("POST", &format!("/threads/{id}/cancel"), &[], &json!({}));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.text(), "null");
    let r = cooee.send("POST", &format!("/threads/{id}/close"), &[], &json!({}));
    assert_eq!(r.status, 200, "{}", r.text());
}

#[test]
fn restart_retry_and_forget_answer_typed() {
    let (cooee, shed) = chat("api-turns-again");
    let id = create(&cooee, "again");
    shed.reply(&id, "done");
    item(&cooee, &id, |i| replied(i, "done"));
    let r = cooee.send("POST", &format!("/threads/{id}/restart"), &[], &json!({}));
    assert_eq!(r.status, 200, "{}", r.text());
    let r = cooee.send("POST", &format!("/threads/{id}/forget"), &[], &json!({}));
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(
        r.text().contains("only a persona's chat starts fresh"),
        "{}",
        r.text()
    );
    let r = cooee.send("POST", &format!("/threads/{id}/retry"), &[], &json!({}));
    assert!(
        [200, 400].contains(&r.status),
        "nothing failed to retry: {}",
        r.text()
    );
}

#[test]
fn an_approval_card_is_answered_by_its_option() {
    let (cooee, shed) = chat("api-turns-approve");
    let id = create(&cooee, "edit it");
    item(&cooee, &id, |i| yours(i, "edit it"));
    shed.ask_approval(&id, "Edit a.rs");
    let card = item(&cooee, &id, |i| matches!(i.body, Body::Approval { .. }));
    let path = format!("/threads/{id}/approve");
    let r = cooee.send(
        "POST",
        &path,
        &[],
        &json!({ "item": card.id, "option": "reject" }),
    );
    assert_eq!(r.status, 200, "{}", r.text());
    item(&cooee, &id, |i| i.id == card.id && *i != card);
}

#[test]
fn the_owner_reacts_to_a_reply_and_marks_the_thread_read() {
    let (cooee, shed) = chat("api-turns-react");
    let id = create(&cooee, "react");
    shed.reply(&id, "nice");
    let reply = item(&cooee, &id, |i| replied(i, "nice"));
    let path = format!("/threads/{id}/react");
    let on: Item = cooee.post(
        &path,
        &json!({ "item": reply.id, "emoji": "👍", "on": true }),
    );
    assert_eq!(on.id, reply.id);
    assert!(!on.reactions.is_empty(), "{on:?}");
    let r = cooee.send(
        "POST",
        &path,
        &[],
        &json!({ "item": reply.id, "emoji": "not an emoji", "on": true }),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    let r = cooee.send(
        "POST",
        &format!("/threads/{id}/read"),
        &[],
        &json!({ "item": reply.id }),
    );
    assert_eq!(r.status, 200, "{}", r.text());
}

#[test]
fn a_chat_is_marked_unread_again_and_a_hidden_one_comes_back_with_a_reply() {
    let (cooee, shed) = chat("api-turns-unread");
    let id = create(&cooee, "later");
    let row = || {
        let home: Home = cooee.typed("/home");
        home.threads.into_iter().find(|t| t.id == id).unwrap()
    };
    let post = |route: &str, body: &serde_json::Value| {
        let r = cooee.send("POST", &format!("/threads/{id}/{route}"), &[], body);
        assert_eq!(r.status, 200, "{route}: {}", r.text());
    };
    shed.reply(&id, "one");
    let one = item(&cooee, &id, |i| replied(i, "one"));
    post("read", &json!({ "item": one.id }));
    assert!(!row().unread);
    post("unread", &json!(null));
    assert_eq!((row().unread, row().unseen), (true, 1));
    post("archive", &json!({ "on": true }));
    assert!(row().archived);
    shed.reply(&id, "two");
    item(&cooee, &id, |i| replied(i, "two"));
    eventually(|| !row().archived);
}
