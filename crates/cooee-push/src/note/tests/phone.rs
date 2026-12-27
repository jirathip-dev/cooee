use cooee_core::{
    ApnsEnv,
    action::Action,
    rules::{Asked, Place, Request, approval},
    shed_proto::ApprovalOption,
};
use serde_json::{Value, json};

use super::*;
use crate::{Push, Sub, apns::tests::apns, crypto::tests::new_key, key::tests::dir};

fn option(id: &str, kind: &str) -> ApprovalOption {
    ApprovalOption {
        id: id.to_owned(),
        name: id.to_owned(),
        kind: kind.to_owned(),
    }
}

fn once() -> Vec<ApprovalOption> {
    vec![option("yes", "allow_once"), option("no", "reject_once")]
}

fn told(body: Body) -> Note {
    let change = Change::Item(Item {
        id: 3,
        at: 3,
        seq: 2,
        speaker: String::new(),
        reactions: Vec::new(),
        body,
    });
    note(&thread(), &Chat::default(), &change, "working", ada, 0).unwrap()
}

fn plain(id: Option<&str>, options: Vec<ApprovalOption>) -> Note {
    let mut card = Card::default();
    card.reach.ask = id.map(str::to_owned);
    told(Body::Approval {
        tool: "Edit src/lib.rs".to_owned(),
        options,
        tapped: None,
        chosen: None,
        card,
    })
}

fn edit(id: &str, path: &str, options: &[ApprovalOption]) -> Note {
    let place = Place {
        folder: "/w".into(),
        ..Place::default()
    };
    let call = json!({ "title": path, "kind": "edit", "rawInput": { "file_path": path },
        "locations": [{ "path": path }] });
    let request = Request::of("edit", Some(&call));
    let action = Action::plain(&request.call());
    let asked = Asked::of(id.to_owned(), options, &action, &place.folder);
    told(approval(action, asked, &place, &request))
}

fn pushed(name: &str, note: &Note) -> Value {
    let phone = Sub {
        device: "phone".to_owned(),
        endpoint: "a".repeat(64),
        apns: ApnsEnv::Production,
    };
    let push = Push::new(&dir(name));
    let (_, _, body) = push.apns_post(&apns("http://x"), &new_key(), &phone, note);
    serde_json::from_slice(&body).unwrap()
}

#[test]
fn only_an_approval_the_agent_can_deny_asks_for_text_from_its_push() {
    let says = |kinds: &[(&str, &str)]| {
        let options = kinds.iter().map(|(id, kind)| option(id, kind));
        plain(Some("q"), options.collect()).category
    };
    let no = ("reject", "reject_once");
    assert_eq!(says(&[no]), Category::Deny, "there is no Allow");
    let lasting = ("reject", "reject_always");
    assert_eq!(says(&[lasting]), Category::Open, "the no would last");
    assert_eq!(says(&[]), Category::Open);
    for kind in ["allow_once", "allow_always", "other", ""] {
        let named = says(&[("deny", kind)]);
        assert_eq!(named, Category::Open, "{kind:?} isn't surely a no");
    }
    assert_eq!(says(&[("deny", "allow_once"), no]), Category::Deny);
}

#[test]
fn two_asks_that_name_no_request_are_both_answered_only_in_the_chat() {
    let waiting = |id: &str| {
        let mut chat = Chat::default();
        for tool in ["first", "second"] {
            let mut card = Card::default();
            card.reach.ask = Some(id.to_owned());
            let (tool, options) = (tool.to_owned(), once());
            let (tapped, chosen) = (None, None);
            chat.push(
                1,
                0,
                Body::Approval {
                    tool,
                    options,
                    tapped,
                    chosen,
                    card,
                },
            );
        }
        let each = chat.items.iter().cloned().map(Change::Item);
        let told = each.map(|c| note(&thread(), &chat, &c, "working", ada, 0).unwrap());
        told.map(|n| n.category).collect::<Vec<_>>()
    };
    assert_eq!(waiting(""), [Category::Open, Category::Open]);
    assert_eq!(waiting("q"), [Category::Deny, Category::Deny]);
    assert_eq!(plain(None, once()).category, Category::Open);
    assert_eq!(edit("", "/w/a.rs", &once()).category, Category::Open);
    assert_eq!(plain(Some("q"), once()).category, Category::Deny);
    assert_eq!(edit("q", "/w/a.rs", &once()).category, Category::Approval);
}

#[test]
fn a_phone_leaves_an_allow_that_needs_face_id_to_the_chat() {
    let inside = edit("q", "/w/a.rs", &once());
    let outside = edit("q", "/etc/hosts", &once());
    let category = |name: &str, note| pushed(name, note)["aps"]["category"].clone();
    assert_eq!(category("push-inside", &inside), "approval");
    assert_eq!(category("push-outside", &outside), "deny");
    let mac = outside.alert().ask.unwrap();
    assert!(mac.allow.face_id && !mac.deny.face_id, "a Mac asks for it");
}

#[test]
fn a_groups_push_opens_the_group_and_names_the_bots_own_card_to_answer() {
    let room = Thread {
        id: "room".to_owned(),
        title: "Trip".to_owned(),
        ..Thread::default()
    };
    let own = edit("q", "/w/a.rs", &once());
    let push = pushed("push-group", &own.clone().in_room(&room, 9));
    assert_eq!(
        (&push["aps"]["thread-id"], &push["url"], &push["item"]),
        (&json!("room"), &json!("/t/room"), &json!(9))
    );
    assert_eq!(push["ask"], json!({ "thread": "t1", "item": 3 }));
    assert_eq!(push["aps"]["category"], "approval");
    assert_eq!(pushed("push-own", &own)["ask"], push["ask"]);
    let done = pushed("push-done", &test_note());
    assert_eq!(done.get("ask"), None);
}
