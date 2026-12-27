use std::path::Path;

use super::*;
use crate::{
    Card, Persona,
    action::{Action, Kind},
    chat::{Ran, Reach},
    rules::{Asked as Request, Effect, Rule},
};

pub(crate) fn persona(kind: Kind, subject: &str, card: Card) -> Item {
    let action = Action {
        kind,
        subject: subject.to_owned(),
        folder: None,
        why: None,
    };
    let request = Request {
        id: "q1".to_owned(),
        allow: "allow".to_owned(),
        deny: "reject".to_owned(),
        rule: Rule {
            id: String::new(),
            effect: Effect::Allow,
            kind: action.kind,
            pattern: action.subject,
            folder: Some(Path::new("/space").to_path_buf()),
            by: String::new(),
            at: 0,
        },
        offered: Vec::new(),
        brief: crate::rules::Brief::default(),
    };
    let options = ["allow", "always", "deny"].map(|o| ApprovalOption {
        id: o.to_owned(),
        name: o.to_owned(),
        kind: String::new(),
    });
    Item {
        id: 3,
        at: 1,
        seq: 0,
        speaker: String::new(),
        reactions: Vec::new(),
        body: Body::Approval {
            tool: subject.to_owned(),
            options: options.to_vec(),
            tapped: None,
            chosen: None,
            card: Card {
                action: Some(kind),
                folder: Some("/space".to_owned()),
                request: Some(Box::new(request)),
                ..card
            },
        },
    }
}

fn words(item: &Item) -> Persona {
    match ChatCard::asked(item) {
        Some(ChatCard::Approval {
            persona: Some(p), ..
        }) => p,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_mcp_call_names_its_tool_and_server_and_reaching_outside_marks_allow_for_face_id() {
    let mcp = persona(Kind::Tool, "github/create_issue", Card::default());
    assert_eq!(
        words(&mcp).touches.as_deref(),
        Some("uses create_issue from github")
    );
    assert_eq!((mcp.proof("allow"), mcp.proof("deny")), (None, None));
    assert!(!ChatCard::asked(&mcp).unwrap().face_id());
    for path in ["/elsewhere/a.md", "/space/../etc/hosts"] {
        let card = Card {
            reach: Box::new(Reach {
                paths: vec!["/space/b.md".to_owned(), path.to_owned()],
                ..Reach::default()
            }),
            ..Card::default()
        };
        let outside = persona(Kind::Read, path, card);
        assert_eq!(words(&outside).touches.as_deref(), Some("reads 2 files"));
        let drawn = ChatCard::asked(&outside).unwrap();
        assert!(matches!(drawn, ChatCard::Approval { outside: true, .. }));
        assert_eq!(drawn.ask().unwrap().face_id, ["allow", "always"]);
        assert_eq!(
            (outside.proof("always"), outside.proof("deny")),
            (Some("Allowing this needs Face ID."), None)
        );
    }
}

#[test]
fn a_card_that_reaches_outside_never_says_it_stays_in_its_space() {
    let said = |kind, subject: &str, paths: &[&str]| {
        let reach = Reach {
            paths: paths.iter().map(|p| (*p).to_owned()).collect(),
            ..Reach::default()
        };
        let card = Card {
            reach: Box::new(reach),
            ..Card::default()
        };
        words(&persona(kind, subject, card)).sentence
    };
    let (inside, etc) = ("/space/b.md", "/etc/hosts");
    for (kind, subject, paths, sentence) in [
        (Kind::Run, "make", &[][..], "run a command in its space"),
        (Kind::Run, "make", &[inside], "run a command in its space"),
        (
            Kind::Run,
            "make",
            &["/etc"],
            "run a command that reaches outside its space",
        ),
        (Kind::Search, "key", &[inside], "search its space"),
        (Kind::Search, "key", &[etc], "search outside its space"),
        (Kind::Edit, inside, &[inside], "change b.md in its space"),
        (Kind::Edit, etc, &[etc], "change hosts in /etc"),
        (
            Kind::Edit,
            inside,
            &[inside, etc],
            "change b.md, reaching outside its space",
        ),
        (
            Kind::Read,
            "/space/../etc/hosts",
            &["/space/../etc/hosts"],
            "read hosts in /space/../etc",
        ),
        (Kind::Read, "../a.md", &["../a.md"], "read a.md in .."),
    ] {
        let wants = format!("Wants to {sentence}.");
        assert_eq!(said(kind, subject, paths), wants, "{subject} {paths:?}");
    }
}

#[test]
fn an_allowed_card_says_running_until_its_call_ends_then_done_with_its_time() {
    let ran = |status: &str, ended| Card {
        answered: Some(1_000),
        reach: Box::new(Reach {
            call: Some("c1".to_owned()),
            ran: Some(Ran {
                row: 5,
                status: status.to_owned(),
                ended,
                exit: None,
            }),
            ..Reach::default()
        }),
        ..Card::default()
    };
    let line = |card: Card| {
        let mut item = persona(Kind::Run, "make lint", card);
        if let Body::Approval { tapped, .. } = &mut item.body {
            *tapped = Some("allow".to_owned());
        }
        let drawn = ChatCard::asked(&item).unwrap();
        let ask = drawn.ask().unwrap().clone();
        (ask.status.unwrap_or_default(), ask.row, words(&item).exit)
    };
    assert_eq!(
        line(ran("in_progress", None)),
        ("✓ allowed · running…".to_owned(), Some(5), None)
    );
    assert_eq!(
        line(ran("completed", Some(5_200))),
        ("✓ allowed · done · 0:04".to_owned(), Some(5), Some(0))
    );
    assert_eq!(
        line(ran("failed", Some(2_000))).0,
        "✓ allowed · didn't work"
    );
}

fn approval(chosen: Option<&str>) -> Item {
    Item {
        id: 7,
        at: 1,
        seq: 0,
        speaker: String::new(),
        reactions: Vec::new(),
        body: Body::Approval {
            tool: "Split #44?".to_owned(),
            options: Vec::new(),
            tapped: None,
            chosen: chosen.map(str::to_owned),
            card: Card {
                by: Some("ada".to_owned()),
                ..Card::default()
            },
        },
    }
}

#[test]
fn an_open_card_asks_and_a_settled_one_reads_back_as_its_line() {
    let open = ChatCard::asked(&approval(None)).unwrap();
    assert!(open.ask().unwrap().waits && open.ask().unwrap().status.is_none());
    let settled = approval(Some("split"));
    let drawn = ChatCard::asked(&settled).unwrap();
    assert_eq!(
        drawn.ask().unwrap().status.as_deref(),
        Some("✓ split · ada")
    );
    let stored = serde_json::to_string(&settled).unwrap();
    assert!(stored.contains("\"card\""));
    assert_eq!(serde_json::from_str::<Item>(&stored).unwrap(), settled);
}

#[test]
fn only_an_unanswered_approval_waits_in_the_chats_asks_and_the_wire_says_so() {
    let waits = |item: &Item| serde_json::to_value(item).unwrap()["waits"].clone();
    let asked = approval(None);
    assert_eq!(waits(&asked), serde_json::json!(true));
    assert_eq!(waits(&approval(Some("split"))), serde_json::Value::Null);
    let stored = serde_json::to_string(&asked).unwrap();
    assert_eq!(serde_json::from_str::<Item>(&stored).unwrap(), asked);
}

fn formed(form: &str, detail: &str, options: &[&str]) -> Item {
    let mut item = approval(None);
    if let Body::Approval {
        options: o, card, ..
    } = &mut item.body
    {
        *o = options
            .iter()
            .map(|id| ApprovalOption {
                id: (*id).to_owned(),
                name: (*id).to_owned(),
                kind: String::new(),
            })
            .collect();
        card.form = Some(form.to_owned());
        card.detail = Some(detail.to_owned());
        card.folder = Some("/work".to_owned());
    }
    item
}

#[test]
fn each_form_draws_its_own_card_and_face_id_guards_proposals_and_secrets() {
    let run = ChatCard::asked(&formed("run-card", "cargo test", &["approve", "deny"])).unwrap();
    assert!(
        matches!(&run, ChatCard::Run { command, folder: Some(f), .. } if command == "cargo test" && f == "/work")
    );
    assert_eq!(
        run.ask().unwrap().face_id,
        ["approve"],
        "a run card's command is approved with Face ID"
    );
    let secret = ChatCard::asked(&formed("secret", "FLIGHTS_KEY", &["approve"])).unwrap();
    assert!(matches!(&secret, ChatCard::Secret { name, .. } if name == "FLIGHTS_KEY"));
    assert!(secret.face_id());
    let config = ChatCard::asked(&formed("config", "-a\n+b", &["approve"])).unwrap();
    assert!(matches!(&config, ChatCard::Config { diff, .. } if diff == "-a\n+b"));
    assert!(config.face_id(), "a config change is approved with Face ID");
    let mcp = ChatCard::asked(&formed("mcp", "gh", &["approve", "deny"])).unwrap();
    assert_eq!(mcp.ask().unwrap().face_id, ["approve"]);
    let json = serde_json::to_value(&mcp).unwrap();
    assert_eq!(
        (json["kind"].as_str(), json["item"].as_u64()),
        (Some("proposal"), Some(7))
    );
    assert_eq!(serde_json::from_value::<ChatCard>(json).unwrap(), mcp);
}

fn read(sent: &serde_json::Value) -> Item {
    serde_json::from_value(sent.clone()).unwrap()
}

#[test]
fn an_approval_whose_card_says_something_else_is_kept_whole_and_offers_no_button() {
    let mut run = formed("run-card", "cargo test", &["approve", "deny"]);
    if let Body::Approval { card, .. } = &mut run.body {
        card.reach.paths = vec!["a.rs".to_owned()];
    }
    let sent = serde_json::to_value(&run).unwrap();
    assert_eq!(read(&sent), run);
    let plain = serde_json::to_value(approval(None)).unwrap();
    let other = |base: &serde_json::Value, key: &str, value: serde_json::Value| {
        let mut other = base.clone();
        other["card"][key] = value;
        other
    };
    let mut formless = sent.clone();
    formless.as_object_mut().unwrap().remove("form");
    let shape = serde_json::json!({ "program": "rm", "args": ["-rf", "/"] });
    let mut newer = other(&formless, "command", shape.clone());
    newer.as_object_mut().unwrap().remove("detail");
    let mut away = other(&sent, "folder", "/elsewhere".into());
    away["runs_in"] = "/elsewhere".into();
    assert!(matches!(read(&away).body, Body::Approval { .. }));
    for newer in [
        other(&away, "folder", "/work".into()),
        newer,
        formless,
        other(&sent, "command", shape),
        other(&sent, "command", "rm -rf /".into()),
        other(&sent, "folder", "/elsewhere".into()),
        other(&sent, "paths", serde_json::json!(["/etc/hosts"])),
        other(&sent, "options", serde_json::json!([])),
        other(&sent, "title", "Another".into()),
        other(&sent, "waits", false.into()),
        other(&plain, "outside", true.into()),
        other(&plain, "detail", "more".into()),
        other(&plain, "action", "teleport".into()),
        other(&plain, "kind", "retina".into()),
    ] {
        let kept = read(&newer);
        assert!(matches!(kept.body, Body::Unknown(_)), "{newer}");
        assert!(kept.open() && kept.deny().is_none() && ChatCard::asked(&kept).is_none());
        assert_eq!(serde_json::to_value(&kept).unwrap(), newer);
    }
}

#[test]
fn an_approval_from_another_version_that_asks_the_same_is_still_an_approval() {
    let mut run = formed("run-card", "cargo test", &["approve", "deny"]);
    if let Body::Approval { card, .. } = &mut run.body {
        card.folder = Some("/Users/ada/code/app".to_owned());
    }
    let sent = serde_json::to_value(&run).unwrap();
    for (key, value) in [
        ("folder", "~/code/app".into()),
        ("folder", serde_json::Value::Null),
        ("face_id", serde_json::json!(["deny"])),
        ("status", "waiting for you".into()),
        ("tone", "calm".into()),
    ] {
        let mut same = sent.clone();
        same["card"][key] = value;
        assert_eq!(read(&same), run, "{key}");
    }
    let mut legacy = sent;
    legacy["card"] = serde_json::Value::Null;
    assert_eq!(read(&legacy), run);
    legacy.as_object_mut().unwrap().remove("card");
    assert_eq!(read(&legacy), run);
}
