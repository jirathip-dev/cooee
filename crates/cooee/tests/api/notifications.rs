use cooee_core::api::{Alert, Created, Said, StreamEvent};
use cooee_core::shed_proto::{ApprovalOption, EventKind, Method, Reported};
use cooee_core::{Body, Item};
use serde_json::{Value, json};

use crate::{
    support::{Cooee, Events, FakeShed},
    threads::{chat, create, eventually, item, page, yours},
};

const STREAM: &str = "/notifications/events";

fn alert(events: &mut Events) -> (String, Alert) {
    loop {
        let e = events.next();
        if let StreamEvent::Alert(alert) = e.event {
            return (e.id, alert);
        }
    }
}

fn over(events: &mut Events) -> String {
    loop {
        if let StreamEvent::AlertOver(over) = events.next().event {
            return over.tag;
        }
    }
}

fn asks(shed: &FakeShed, id: &str, tool: &str) {
    let option = |id: &str, kind: &str| ApprovalOption {
        id: id.to_owned(),
        name: id.to_owned(),
        kind: kind.to_owned(),
    };
    let ask = EventKind::ApprovalRequest {
        id: format!("ask-{tool}"),
        tool: tool.to_owned(),
        options: vec![option("once", "allow_once"), option("no", "reject_once")],
        call: Some(json!({ "title": tool, "kind": "execute", "rawInput": { "command": tool } })),
        parent_call: None,
    };
    let name = shed.newest(id);
    shed.with(|w| w.emit(&name, ask));
}

fn answers(shed: &FakeShed) -> Vec<(String, String)> {
    let said = |(m, p): (Method, Value)| {
        let text = p.get("text").filter(|_| m == Method::Send)?.as_str()?;
        let sent: Value = serde_json::from_str(text.get(text.find('{')?..)?).ok()?;
        let word = |k: &str| Some(sent.get(k)?.as_str()?.to_owned());
        Some((word("request")?, word("approve")?))
    };
    shed.seen().into_iter().filter_map(said).collect()
}

fn approve(cooee: &Cooee, thread: &str, item: u64, option: &str) {
    let answer = json!({ "item": item, "option": option });
    let r = cooee.send("POST", &format!("/threads/{thread}/approve"), &[], &answer);
    assert_eq!(r.status, 200, "{}", r.text());
}

fn paired(cooee: &Cooee) -> Cooee {
    let mut other = cooee.stranger();
    other.cookie = format!("cooee={}", other.pair().expect("pair second device"));
    other
}

#[test]
fn a_mac_answers_the_second_of_two_asks_and_the_first_still_waits() {
    let (cooee, shed) = chat("api-notifications-ask");
    let _: Value = cooee.post("/personas", &json!({ "name": "Ada", "agent": "fake-acp" }));
    let start = json!({ "agent": "fake-acp", "text": "tidy", "random_id": "n1", "profile": "ada" });
    let id = cooee.post::<_, Created>("/threads", &start).id;
    item(&cooee, &id, |i| yours(i, "tidy"));
    let mut mac = cooee.events(STREAM, "");
    assert!(matches!(mac.next().event, StreamEvent::Changed(_)));
    let mut told = |line: &str| {
        asks(&shed, &id, line);
        let (_, got) = alert(&mut mac);
        assert_eq!((got.thread.as_str(), got.waits), (id.as_str(), true));
        assert_eq!(got.title, "Ada needs you");
        assert!(got.body.starts_with(&format!("Run {line} in ")), "{got:?}");
        let ask = got.ask.clone().expect("answers");
        (got, ask)
    };
    let (first, second) = (told("rm old.txt"), told("rm new.txt"));
    assert_ne!((&first.0.tag, first.1.item), (&second.0.tag, second.1.item));
    let given = |request: &str, option: &str| (format!("ask-rm {request}"), option.to_owned());
    approve(
        &cooee,
        &second.1.thread,
        second.1.item,
        &second.1.allow.option,
    );
    eventually(|| answers(&shed) == [given("new.txt", "once")]);
    assert_eq!(over(&mut mac), second.0.tag);
    let waits = |item: u64| {
        page(&cooee, &id)
            .items
            .iter()
            .any(|i| i.id == item && i.waits())
    };
    assert!(waits(first.1.item) && !waits(second.1.item));
    approve(&cooee, &first.1.thread, first.1.item, &first.1.deny.option);
    eventually(|| answers(&shed) == [given("new.txt", "once"), given("old.txt", "no")]);
    assert_eq!(over(&mut mac), first.0.tag);
}

#[test]
fn an_ask_told_only_by_its_title_has_no_buttons_and_its_card_answers_its_own_request() {
    let (cooee, shed) = chat("api-notifications-plain");
    let mut mac = cooee.events(STREAM, "");
    assert!(matches!(mac.next().event, StreamEvent::Changed(_)));
    let id = create(&cooee, "tidy up");
    item(&cooee, &id, |i| yours(i, "tidy up"));
    for tool in ["first", "second"] {
        asks(&shed, &id, tool);
        let (_, got) = alert(&mut mac);
        assert_eq!((got.body.as_str(), got.waits, got.ask), (tool, true, None));
    }
    let asked = |i: &Item| matches!(&i.body, Body::Approval { tool, .. } if tool == "second");
    let second = item(&cooee, &id, asked);
    approve(&cooee, &id, second.id, "no");
    eventually(|| answers(&shed) == [("ask-second".to_owned(), "no".to_owned())]);
}

#[test]
fn only_the_mac_in_use_hears_and_a_stream_opened_again_gets_what_it_missed() {
    let (cooee, shed) = chat("api-notifications-here");
    let other = paired(&cooee);
    let (mut desk, mut lap) = (cooee.events(STREAM, ""), other.events(STREAM, ""));
    let start = desk.next().id;
    lap.next();
    let id = create(&cooee, "go");
    item(&cooee, &id, |i| yours(i, "go"));
    let _: Said = cooee.post("/notifications/here", &json!({ "alerts": true }));
    asks(&shed, &id, "first");
    let (first, got) = alert(&mut desk);
    assert_eq!(got.body, "first");
    let r = cooee.send("DELETE", "/notifications/here", &[], &json!({}));
    assert_eq!(r.status, 200, "{}", r.text());
    let name = shed.newest(&id);
    let failed = Reported {
        state: "error".to_owned(),
        note: Some("no network".to_owned()),
        ..Reported::default()
    };
    shed.with(|w| w.emit(&name, EventKind::State(Box::new(failed))));
    assert_eq!(alert(&mut desk).1.body, "no network");
    assert_eq!(
        alert(&mut lap).1.body,
        "no network",
        "it never heard the first"
    );
    let missed = |c: &Cooee, since: &str| {
        let mut again = c.events(STREAM, &format!("Last-Event-ID: {since}\r\n"));
        alert(&mut again).1.body
    };
    assert_eq!(
        missed(&cooee, &start),
        "no network",
        "the failed turn closed the first"
    );
    assert_eq!(missed(&cooee, &first), "no network");
    assert_eq!(missed(&other, &start), "no network");
}

#[test]
fn an_unpaired_device_hears_nothing() {
    let (cooee, _shed) = chat("api-notifications-unpaired");
    let stranger = cooee.stranger();
    assert_eq!(stranger.get(STREAM).status, 401);
    let r = stranger.send("POST", "/notifications/here", &[], &json!({}));
    assert_eq!(r.status, 401);
}
