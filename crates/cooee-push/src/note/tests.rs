use cooee_core::{Item, Turn, rules::Asked};

use super::*;

mod phone;

pub(crate) fn test_note() -> Note {
    Note {
        title: "Fix the build".to_owned(),
        body: "needs you".to_owned(),
        tag: "t1".to_owned(),
        url: "/t/t1".to_owned(),
        item: 7,
        category: Category::Open,
        level: Level::Active,
        ask: None,
    }
}

fn ada() -> String {
    "Ada".to_owned()
}

fn thread() -> Thread {
    Thread {
        id: "t1".to_owned(),
        title: "Fix the build".to_owned(),
        agent: "codex".to_owned(),
        ..Thread::default()
    }
}

fn turn(state: &str, note: Option<&str>) -> Change {
    Change::State(Turn {
        state: state.to_owned(),
        note: note.map(str::to_owned),
        ..Turn::default()
    })
}

fn finished_chat() -> Chat {
    let mut chat = Chat::default();
    chat.push(
        1,
        0,
        Body::You {
            text: "hi".to_owned(),
            random_id: "r".to_owned(),
            files: Vec::new(),
            routine: None,
            via: None,
            aside: false,
        },
    );
    chat.push(
        2,
        1,
        Body::Agent {
            text: "\n**All** tests pass.\nMore.".to_owned(),
            stop_reason: "end_turn".to_owned(),
        },
    );
    chat
}

fn approval(tapped: Option<&str>) -> Change {
    Change::Item(Item {
        id: 3,
        at: 3,
        seq: 2,
        speaker: String::new(),
        reactions: Vec::new(),
        body: Body::Approval {
            tool: "Edit src/lib.rs".to_owned(),
            options: Vec::new(),
            tapped: tapped.map(str::to_owned),
            chosen: None,
            card: cooee_core::Card::default(),
        },
    })
}

fn n(title: &str, body: &str, item: u64) -> Note {
    Note {
        title: title.to_owned(),
        body: body.to_owned(),
        tag: "t1".to_owned(),
        url: "/t/t1".to_owned(),
        item,
        category: Category::Open,
        level: Level::Active,
        ask: None,
    }
}

#[test]
fn a_push_for_each_trigger_and_none_otherwise() {
    let chat = finished_chat();
    let t = thread();
    let at = |change: &Change, was| note(&t, &chat, change, was, ada, 0);
    assert_eq!(
        at(&approval(None), "working"),
        Some(Note {
            level: Level::TimeSensitive,
            ask: Some(Asks {
                session: "t1".to_owned(),
                item: 3,
                answers: None,
            }),
            ..n("Ada needs you", "Edit src/lib.rs", 3)
        })
    );
    assert_eq!(at(&approval(Some("allow")), "working"), None);
    assert_eq!(
        at(&turn("done", None), "working"),
        Some(Note {
            category: Category::Reply,
            ..n("Ada", "All tests pass.", 2)
        })
    );
    assert_eq!(at(&turn("done", None), "done"), None);
    assert_eq!(
        at(&turn("error", Some("rate limited")), "working"),
        Some(n("Ada couldn’t reply", "rate limited", 2))
    );
    assert_eq!(at(&turn("working", None), "done"), None);
    assert_eq!(at(&Change::Text("x".to_owned()), "working"), None);
    assert_eq!(
        serde_json::to_value(n("Fix the build", "x", 2)).unwrap(),
        serde_json::json!({"title": "Fix the build", "body": "x", "tag": "t1", "url": "/t/t1", "item": 2})
    );
}

#[test]
fn a_muted_thread_sends_no_push_until_its_mute_ends() {
    let chat = finished_chat();
    let muted = Thread {
        muted: 5_000,
        ..thread()
    };
    let ask = approval(None);
    assert_eq!(note(&muted, &chat, &ask, "working", ada, 4_999), None);
    let done = turn("done", None);
    assert_eq!(note(&muted, &chat, &done, "working", ada, 4_999), None);
    assert!(note(&muted, &chat, &ask, "working", ada, 5_000).is_some());
    assert!(note(&thread(), &chat, &ask, "working", ada, 4_999).is_some());
}

#[test]
fn a_mac_can_answer_only_an_ask_with_a_one_time_yes_and_a_no() {
    let option = |id: &str, kind: &str| cooee_core::shed_proto::ApprovalOption {
        id: id.to_owned(),
        name: id.to_owned(),
        kind: kind.to_owned(),
    };
    let ask = |form: Option<&str>, offered: &[(&str, &str)]| {
        let Change::Item(mut item) = approval(None) else {
            return None;
        };
        if let Body::Approval { options, card, .. } = &mut item.body {
            *options = offered.iter().map(|(id, kind)| option(id, kind)).collect();
            card.form = form.map(str::to_owned);
            card.request = Some(Box::new(request("Change src/lib.rs", true, true)));
        }
        let change = Change::Item(item);
        note(&thread(), &Chat::default(), &change, "working", ada, 0)?
            .in_room(
                &Thread {
                    id: "room".to_owned(),
                    title: "Trip".to_owned(),
                    ..Thread::default()
                },
                9,
            )
            .alert()
            .into()
    };
    let (once, always, no) = (
        ("ok", "allow_once"),
        ("always", "allow_always"),
        ("no", "reject_once"),
    );
    let answer = |option: &str| AlertAnswer {
        option: option.to_owned(),
        face_id: false,
    };
    let alert = ask(None, &[once, always, no]).unwrap();
    assert_eq!(
        (alert.title.as_str(), alert.thread.as_str(), alert.waits),
        ("Trip · Ada needs you", "room", true)
    );
    assert_eq!(alert.tag, Alert::card_tag("room", "t1", 3));
    assert_eq!(
        alert.ask,
        Some(AlertAsk {
            thread: "t1".to_owned(),
            item: 3,
            allow: answer("ok"),
            deny: answer("no"),
        }),
        "the answer goes to the bot's own session"
    );
    assert_eq!(ask(None, &[always, no]).unwrap().ask, None);
    let never = ("no", "reject_always");
    assert_eq!(ask(None, &[once, never]).unwrap().ask, None);
    assert_eq!(ask(None, &[no]).unwrap().ask, None);
    assert_eq!(ask(None, &[once]).unwrap().ask, None);
    assert_eq!(ask(Some("secret"), &[once, no]).unwrap().ask, None);
}

fn request(line: &str, whole: bool, once: bool) -> Asked {
    let yes = if once { "allow_once" } else { "allow_always" };
    let request = serde_json::json!({ "id": "q", "allow": "a", "deny": "d",
        "offered": [{ "id": "a", "name": "Yes", "kind": yes },
                    { "id": "d", "name": "No", "kind": "reject_once" }],
        "brief": { "line": line, "whole": whole },
        "rule": { "effect": "allow", "kind": "edit", "pattern": "a.rs" } });
    serde_json::from_value(request).unwrap()
}

fn asked(tool: &str, request: Option<Asked>, paths: &[&str]) -> Alert {
    let options = [("allow", "allow_once"), ("deny", "reject_once")];
    let options = options.map(|(id, kind)| cooee_core::shed_proto::ApprovalOption {
        id: id.to_owned(),
        name: id.to_owned(),
        kind: kind.to_owned(),
    });
    let mut card = Card {
        request: request.map(Box::new),
        ..Card::default()
    };
    card.reach.paths = paths.iter().map(|p| (*p).to_owned()).collect();
    let change = Change::Item(Item {
        id: 3,
        at: 3,
        seq: 2,
        speaker: String::new(),
        reactions: Vec::new(),
        body: Body::Approval {
            tool: tool.to_owned(),
            options: options.into(),
            tapped: None,
            chosen: None,
            card,
        },
    });
    let n = note(&thread(), &Chat::default(), &change, "working", ada, 0);
    n.unwrap().alert()
}

#[test]
fn a_mac_answers_only_an_ask_it_shows_in_full() {
    let long = |n: usize| "x".repeat(n);
    let asked = |line: &str| asked("make", Some(request(line, true, true)), &[]);
    assert!(asked(&long(120)).ask.is_some());
    let cut = asked(&format!("{} && rm -rf ~", long(120)));
    assert_eq!(cut.ask, None, "what follows can't be read");
    assert!(cut.waits && cut.body.ends_with('…'));
    assert_eq!(cut.body.chars().count(), 120);
    assert_eq!(cut.tag, Alert::card_tag("t1", "t1", 3));
    for tool in ["ls\nrm -rf ~", "ls \u{202e}~ fr- mr", "ls\u{200b}"] {
        assert_eq!(asked(tool).ask, None, "{tool:?}");
    }
}

#[test]
fn a_bots_ask_says_its_action_and_is_answered_only_when_the_line_says_all_and_the_yes_is_one_time()
{
    let from = |line: &str, whole: bool, once: bool| {
        let request = Some(request(line, whole, once));
        let alert = asked("/work/a.rs", request, &["/work/a.rs"]);
        (alert.body, alert.ask.is_some())
    };
    let says = |line: &str, answers| (line.to_owned(), answers);
    let (read, change) = ("Read /work/a.rs", "Change /work/a.rs");
    assert_eq!(from(read, true, true), says(read, true));
    assert_eq!(from(change, true, true), says(change, true));
    assert_eq!(from(change, false, true), says(change, false));
    assert_eq!(from(change, true, false), says(change, false), "it lasts");
    assert_eq!(
        from("", true, true),
        says("/work/a.rs", false),
        "an old card"
    );
}

#[test]
fn an_ask_that_names_no_request_or_has_no_no_is_answered_only_in_the_chat() {
    let line = "Change /work/a.rs";
    let answers = |request| asked(line, request, &["/work/a.rs"]).ask.is_some();
    let whole = || request(line, true, true);
    assert!(answers(Some(whole())));
    assert!(!answers(None), "shed would answer its oldest request");
    let blank = |blank: fn(&mut Asked) -> &mut String| {
        let mut request = whole();
        blank(&mut request).clear();
        Some(request)
    };
    assert!(!answers(blank(|a| &mut a.id)));
    assert!(!answers(blank(|a| &mut a.allow)));
    assert!(!answers(blank(|a| &mut a.deny)));
}

#[test]
fn a_group_bots_own_session_leaves_its_failure_to_the_group() {
    let member = Thread {
        room: "room".to_owned(),
        ..thread()
    };
    let chat = finished_chat();
    let of = |change| note(&member, &chat, &change, "working", ada, 0);
    assert_eq!(of(turn("error", Some("rate limited"))), None);
    assert!(of(approval(None)).is_some());
}
