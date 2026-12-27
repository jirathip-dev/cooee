use super::persona_rules::persona;
use cooee_core::{
    Body, ChatCard, Item, Queued,
    api::{Approve, Created, Home},
    pairing::Assertion,
};
use serde_json::json;

use crate::{
    support::{Authenticator, Cooee, FakeShed},
    threads::{chat, create, eventually, item, page, yours},
};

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

#[test]
fn a_bot_with_no_screen_has_none_to_watch_or_take() {
    let (cooee, _shed) = chat("api-turns-screen");
    let id = create(&cooee, "look");
    item(&cooee, &id, |i| yours(i, "look"));
    let screen = format!("/threads/{id}/screen");
    let watch = cooee.send("GET", &screen, &[], &json!({}));
    assert_eq!(watch.status, 400, "{}", watch.text());
    let take = cooee.send("POST", &format!("{screen}/take"), &[], &json!({}));
    assert_eq!(take.status, 400, "{}", take.text());
    let steps = json!([{ "do": "move", "x": 1, "y": 2 }]);
    let input = cooee.send("POST", &format!("{screen}/input"), &[], &steps);
    assert_eq!(input.status, 400, "{}", input.text());
    let done = cooee.send("POST", &format!("{screen}/done"), &[], &json!({}));
    assert_eq!(done.status, 200, "nothing to give back: {}", done.text());
}

fn scouting(name: &str, scratch: bool) -> (Cooee, FakeShed, String) {
    let (cooee, shed) = chat(name);
    persona(&cooee, "scout", "");
    let start = json!({ "agent": "fake-acp", "text": "look", "random_id": "p1",
        "profile": "scout", "setup": scratch, "folder": if scratch { "scratch" } else { "" } });
    let id = cooee.post::<_, Created>("/threads", &start).id;
    item(&cooee, &id, |i| yours(i, "look"));
    (cooee, shed, id)
}

#[test]
fn allowing_an_ask_outside_the_bots_folder_needs_the_owners_passkey() {
    let (cooee, shed, id) = scouting("api-turns-proof", false);
    let edit = json!({ "toolCallId": "e1", "title": "Edit", "kind": "edit",
        "locations": [{ "path": "/etc/hosts" }] });
    shed.ask_call(&id, edit);
    let card = item(&cooee, &id, |i| matches!(i.body, Body::Approval { .. }));
    let marked = ChatCard::asked(&card)
        .unwrap()
        .ask()
        .unwrap()
        .face_id
        .clone();
    assert_eq!(marked, ["allow", "always"]);
    let path = format!("/threads/{id}/approve");
    let answer = |passkey: Option<Assertion>| {
        let body = Approve {
            item: card.id,
            option: "allow".to_owned(),
            value: None,
            passkey,
        };
        cooee.send("POST", &path, &[], &body)
    };
    let refused = |passkey, why: &str| {
        let r = answer(passkey);
        assert_eq!(r.status, 403, "{}", r.text());
        assert!(r.text().contains(why), "{}", r.text());
        assert!(item(&cooee, &id, |i| i.id == card.id).waits(), "{why}");
    };
    refused(None, "Allowing this needs Face ID.");
    let key = Authenticator::new(&cooee);
    refused(Some(key.get(&cooee)), "No passkey for this cooee");
    key.save(&cooee);
    let forged = Assertion {
        sig: "AAAA".to_owned(),
        ..key.get(&cooee)
    };
    refused(Some(forged), "signature");
    let proof = key.get(&cooee);
    let r = answer(Some(proof.clone()));
    assert_eq!(r.status, 200, "{}", r.text());
    item(&cooee, &id, |i| i.id == card.id && !i.waits());
    let r = answer(Some(proof));
    assert_eq!(r.status, 403, "a proof works once: {}", r.text());
}

#[test]
fn a_command_run_elsewhere_and_a_deletion_say_so_and_need_the_owners_passkey() {
    let (cooee, shed, id) = scouting("api-turns-elsewhere", false);
    let run = |key: &str| {
        json!({ "toolCallId": key, "title": "make", "kind": "execute",
            "rawInput": { "command": "make", key: "/elsewhere" } })
    };
    let file = |kind: &str| {
        json!({ "toolCallId": kind, "title": "file", "kind": kind,
            "locations": [{ "path": "/elsewhere/file" }] })
    };
    let runs = "Wants to run a command that reaches outside its space.";
    for (call, sentence) in [
        (run("cwd"), runs),
        (run("workdir"), runs),
        (file("edit"), "Wants to change file in /elsewhere."),
        (file("delete"), "Wants to delete file in /elsewhere."),
        (file("move"), "Wants to move file in /elsewhere."),
    ] {
        let named = call["toolCallId"].as_str().unwrap().to_owned();
        let runs = call["kind"] == "execute";
        shed.ask_call(&id, call);
        let asked = item(
            &cooee,
            &id,
            |i| matches!(&i.body, Body::Approval { card, .. } if card.reach.call.as_ref() == Some(&named)),
        );
        let drawn = ChatCard::asked(&asked).unwrap();
        assert_eq!(drawn.ask().unwrap().face_id, ["allow", "always"], "{named}");
        let ChatCard::Approval {
            persona, folder, ..
        } = drawn
        else {
            panic!("{named}: not an approval");
        };
        assert_eq!(persona.unwrap().sentence, sentence, "{named}");
        assert_eq!(folder.as_deref() == Some("/elsewhere"), runs, "{named}");
        let body = Approve {
            item: asked.id,
            option: "allow".to_owned(),
            value: None,
            passkey: None,
        };
        let path = format!("/threads/{id}/approve");
        assert_eq!(cooee.send("POST", &path, &[], &body).status, 403, "{named}");
    }
}

#[test]
fn a_bots_scratch_chat_needs_the_owners_passkey_outside_its_scratch_folder() {
    let (cooee, shed, id) = scouting("api-turns-scratch", true);
    let scratch = cooee.data.join("scratch").join(&id).display().to_string();
    let runs = |key: &str, at: &str| {
        json!({ "toolCallId": key, "title": "make", "kind": "execute",
            "rawInput": { "command": "make", "workdir": at } })
    };
    let edits = |key: &str, path: &str| {
        json!({ "toolCallId": key, "title": "file", "kind": "edit",
            "locations": [{ "path": path }] })
    };
    let path = format!("/threads/{id}/approve");
    for (call, outside) in [
        (runs("away", "/elsewhere"), true),
        (runs("up", ".."), true),
        (edits("file-away", "/elsewhere/file"), true),
        (runs("here", &scratch), false),
        (edits("file-here", &format!("{scratch}/file")), false),
    ] {
        let named = call["toolCallId"].as_str().unwrap().to_owned();
        shed.ask_call(&id, call);
        let asked = item(
            &cooee,
            &id,
            |i| matches!(&i.body, Body::Approval { card, .. } if card.reach.call.as_ref() == Some(&named)),
        );
        let Body::Approval { card, .. } = &asked.body else {
            panic!("{named}: not an approval");
        };
        assert_eq!(card.folder.as_ref(), Some(&scratch), "{named}");
        let marked = ChatCard::asked(&asked)
            .unwrap()
            .ask()
            .unwrap()
            .face_id
            .clone();
        let proven: &[&str] = if outside { &["allow", "always"] } else { &[] };
        assert_eq!(marked, proven, "{named}");
        let answer = |option: &str| {
            let body = json!({ "item": asked.id, "option": option });
            cooee.send("POST", &path, &[], &body).status
        };
        if outside {
            assert_eq!((answer("allow"), answer("always")), (403, 403), "{named}");
        } else {
            assert_eq!(answer("allow"), 200, "{named}");
        }
    }
}
