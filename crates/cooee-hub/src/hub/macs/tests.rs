use std::{fs, path::Path};

use cooee_core::shed_proto::{ApprovalOption, EventKind};
use cooee_core::{Config, Providers, Shed};
use serde_json::json;

use super::super::Seed;
use super::super::tests::{ask, event, hub, scratch, seed, state};
use super::*;

fn alert(tag: &str) -> Alert {
    Alert {
        tag: tag.to_owned(),
        ..Alert::default()
    }
}

fn next(mac: &mut Listening) -> Option<Alert> {
    let told = std::iter::from_fn(|| mac.rx.try_recv().ok()).find(|t| t.alert().is_some())?;
    told.alert().filter(|_| told.reaches(&mac.device)).cloned()
}

fn over(mac: &mut Listening) -> Option<String> {
    let told = mac.rx.try_recv().ok()?;
    let over = told.alert().is_none() && told.reaches(&mac.device);
    told.tag().filter(|_| over).map(str::to_owned)
}

fn here(alerts: bool, chat: Option<&str>) -> Here {
    let chat = chat.map(str::to_owned);
    Here {
        alerts,
        chat,
        idle: 0,
    }
}

fn tags(missed: &[Told]) -> Vec<&str> {
    missed.iter().filter_map(Told::tag).collect()
}

fn option(id: &str, kind: &str) -> ApprovalOption {
    ApprovalOption {
        id: id.to_owned(),
        name: id.to_owned(),
        kind: kind.to_owned(),
    }
}

fn asks(tool: &str) -> EventKind {
    let options = vec![
        option("allow", "allow_once"),
        option("always", "allow_always"),
        option("deny", "reject_once"),
    ];
    let call = json!({ "title": tool, "kind": "execute", "rawInput": { "command": tool } });
    ask("a1".to_owned(), tool.to_owned(), options, Some(call))
}

fn newest(hub: &Hub) -> u64 {
    let items = hub.slice("t", None, 1, 0).unwrap().items;
    items.last().unwrap().id
}

fn with_ada(dir: &Path, notify: &str) -> Arc<Hub> {
    let home = dir.join("config/agents/ada");
    fs::create_dir_all(&home).unwrap();
    let toml = format!("name = \"Ada\"\nagent = \"x\"\n{notify}");
    fs::write(home.join("agent.toml"), toml).unwrap();
    let meta = json!({ "format": 1, "thread": { "id": "t", "title": "Ferries", "messages": [],
        "terminal": "cooee-t", "profile": "ada" } });
    fs::write(dir.join("data/threads/t.json"), meta.to_string()).unwrap();
    fs::write(dir.join("data/threads/t.jsonl"), "").unwrap();
    Hub::open(Seed {
        shed: Shed::new(Some(&dir.join("no-shed-dir"))),
        providers: Providers::default(),
        data: &dir.join("data"),
        config: &Config {
            path: Some(dir.join("config/config.toml")),
            ..Config::default()
        },
    })
    .unwrap()
}

#[test]
fn only_the_mac_in_use_gets_an_alert_and_every_mac_gets_it_while_none_is() {
    let hub = hub(&scratch("macs-in-use"));
    let (desk, lap) = (hub.listen("desk", None), hub.listen("lap", None));
    let to = |at| lock(&hub.areas.macs.macs).keep(alert("t"), at);
    let reaches = |t: &Told| (t.reaches("desk"), t.reaches("lap"));
    assert_eq!(reaches(&to(now())), (true, true));
    assert!(!hub.mac_in_use(now()));
    hub.mac_here("desk", Some(here(true, None)));
    assert_eq!(reaches(&to(now())), (true, false));
    assert!(!hub.mac_in_use(now() + LEASE), "it stopped saying so");
    hub.mac_here("desk", None);
    assert_eq!(reaches(&to(now())), (true, true));
    drop((desk, lap));
}

#[test]
fn of_two_macs_in_use_only_the_one_touched_last_gets_an_alert() {
    let hub = hub(&scratch("macs-two"));
    let _open = (hub.listen("desk", None), hub.listen("lap", None));
    let touched = |device: &str, idle: u64| {
        let here = Here {
            idle,
            ..here(true, None)
        };
        hub.mac_here(device, Some(here));
    };
    let gets = || {
        let told = lock(&hub.areas.macs.macs).keep(alert("t"), now());
        let both = ["desk", "lap"].into_iter().filter(|d| told.reaches(d));
        both.collect::<Vec<_>>()
    };
    touched("desk", 5_000);
    touched("lap", 60_000);
    assert_eq!(gets(), ["desk"]);
    touched("desk", 90_000);
    assert_eq!(gets(), ["lap"], "whichever spoke last");
    let used = now();
    for mac in lock(&hub.areas.macs.macs).open.values_mut() {
        mac.used = used;
    }
    assert_eq!(gets(), ["lap"], "a tie always goes the same way");
    hub.mac_here("lap", None);
    assert_eq!(gets(), ["desk"]);
}

#[test]
fn a_mac_is_in_use_only_while_its_alert_stream_is_open() {
    let hub = hub(&scratch("macs-open"));
    hub.mac_here("desk", Some(here(true, None)));
    assert!(!hub.mac_in_use(now()), "nothing would show its alerts");
    let (one, two) = (hub.listen("desk", None), hub.listen("desk", None));
    hub.mac_here("desk", Some(here(true, None)));
    drop(one);
    assert!(hub.mac_in_use(now()));
    drop(two);
    assert!(!hub.mac_in_use(now()));
}

#[test]
fn a_stream_opened_again_gets_the_alerts_it_missed_but_no_old_ones() {
    let hub = hub(&scratch("macs-missed"));
    let from = hub.listen("desk", None).from;
    let at = now();
    let tags = |since| {
        let missed = std::mem::take(&mut hub.listen("desk", since).missed);
        let tags = missed.iter().filter_map(Told::tag);
        tags.map(str::to_owned).collect::<Vec<_>>()
    };
    let keep = |tag, at| lock(&hub.areas.macs.macs).keep(alert(tag), at).id;
    keep("old", at - REPLAY - 1);
    let one = keep("one", at);
    keep("two", at);
    assert_eq!(tags(Some(from)), ["one", "two"]);
    assert_eq!(tags(Some(one)), ["two"]);
    assert_eq!(tags(None), Vec::<String>::new());
}

#[test]
fn an_ask_reaches_the_mac_with_the_bots_name_and_its_one_time_answers() {
    let dir = scratch("macs-ask");
    let hub = with_ada(&dir, "");
    let mut mac = hub.listen("desk", None);
    hub.apply(event("t", 1, asks("make")));
    let got = next(&mut mac).unwrap();
    let said = (got.title.as_str(), got.body.as_str(), got.thread.as_str());
    assert_eq!(said, ("Ada needs you", "Run make in its own folder", "t"));
    let ask = got.ask.unwrap();
    let answers = (ask.allow.option.as_str(), ask.deny.option.as_str());
    assert_eq!((ask.thread.as_str(), answers), ("t", ("allow", "deny")));
    let (thread, _) = hub.thread("t").unwrap();
    assert_eq!(thread.id, ask.thread);
}

#[test]
fn a_mac_hears_of_a_failed_and_a_finished_turn_unless_the_bot_never_notifies() {
    let heard = |name, notify| {
        let hub = with_ada(&scratch(name), notify);
        let mut mac = hub.listen("desk", None);
        hub.apply(event("t", 1, state("working", None)));
        hub.apply(event("t", 2, state("error", Some("no network"))));
        hub.apply(event("t", 3, state("working", None)));
        hub.apply(event("t", 4, state("done", None)));
        std::iter::from_fn(|| next(&mut mac).map(|a| a.title)).collect::<Vec<_>>()
    };
    let both = ["Ada couldn’t reply", "Ada"];
    assert_eq!(heard("macs-all", ""), both);
    assert_eq!(heard("macs-needs", "notify = \"needs\"\n"), both);
    let quiet = Vec::<String>::new();
    assert_eq!(heard("macs-none", "notify = \"none\"\n"), quiet);
}

#[test]
fn a_muted_chat_sends_the_mac_nothing() {
    let dir = scratch("macs-muted");
    seed(&dir, "t", "");
    let hub = hub(&dir);
    let mut mac = hub.listen("desk", None);
    hub.mute("t", now() + 60_000).unwrap();
    hub.apply(event("t", 1, asks("Edit a.rs")));
    assert_eq!(next(&mut mac), None);
    hub.mute("t", 0).unwrap();
    hub.apply(event("t", 2, state("error", None)));
    assert_eq!(next(&mut mac).unwrap().title, "t couldn’t reply");
}

#[test]
fn a_chat_muted_since_isnt_replayed_until_it_may_speak_again() {
    let dir = scratch("macs-muted-since");
    seed(&dir, "t", "");
    seed(&dir, "loud", "");
    let hub = hub(&dir);
    let from = hub.listen("desk", None).from;
    hub.apply(event("t", 1, asks("make")));
    hub.apply(event("loud", 1, asks("make")));
    let missed = || {
        let again = hub.listen("desk", Some(from));
        let chats = again.missed.iter().filter_map(Told::alert);
        chats.map(|a| a.thread.clone()).collect::<Vec<_>>()
    };
    assert_eq!(missed(), ["t", "loud"]);
    hub.mute("t", now() + 60_000).unwrap();
    assert_eq!(missed(), ["loud"]);
    hub.mute("t", 0).unwrap();
    assert_eq!(missed(), ["t", "loud"], "it still waits");
}

#[test]
fn an_answer_shed_refuses_doesnt_take_the_ask_down() {
    use cooee_core::shed_proto::{ErrorCode, Method, RpcError};
    let dir = scratch("macs-refused");
    seed(&dir, "t", "");
    let (hub, server) = super::super::tests::followed("cooee-t", &dir);
    let mut mac = hub.listen("desk", None);
    hub.apply(event("t", 1, state("working", None)));
    hub.apply(event("t", 2, asks("make")));
    assert!(next(&mut mac).unwrap().waits);
    let item = newest(&hub);
    let overs = |mac: &mut Listening| {
        let told = std::iter::from_fn(|| mac.rx.try_recv().ok());
        told.filter(|t| t.alert().is_none()).count()
    };
    server.fail(Method::Send, RpcError::new(ErrorCode::Internal, "stuck"));
    assert!(hub.approve("t", item, "allow", None, "mac").is_err());
    assert_eq!(overs(&mut mac), 0, "it still waits");
    server.answer(Method::Send, json!({}));
    hub.approve("t", item, "allow", None, "mac").unwrap();
    assert_eq!(overs(&mut mac), 1);
}

#[test]
fn two_asks_in_one_chat_are_two_alerts_and_an_answered_one_never_comes_back() {
    let dir = scratch("macs-settled");
    seed(&dir, "t", "");
    let hub = hub(&dir);
    let mut mac = hub.listen("desk", None);
    let from = mac.from;
    hub.apply(event("t", 1, asks("Edit a.rs")));
    let (first, on_first) = (next(&mut mac).unwrap(), newest(&hub));
    hub.apply(event("t", 2, asks("Edit b.rs")));
    let (second, on_second) = (next(&mut mac).unwrap(), newest(&hub));
    assert_ne!(first.tag, second.tag, "a click names the card it was on");
    let settle = |item: u64| {
        let live = hub.live("t").unwrap();
        let mut live = lock(&live);
        live.chat.tap(item, "allow", "phone", now()).unwrap();
        let chosen = live.chat.update(item, 0, |b| {
            if let cooee_core::Body::Approval { chosen, .. } = b {
                *chosen = Some("allow".to_owned());
            }
        });
        let change = vec![cooee_core::Change::Item(chosen.unwrap())];
        live.publish(&hub, change).unwrap();
    };
    settle(on_first);
    assert_eq!(over(&mut mac), Some(first.tag.clone()));
    let again = hub.listen("desk", Some(from));
    assert_eq!(tags(&again.missed), [&second.tag, &first.tag]);
    let asks = again.missed.iter().filter_map(Told::alert);
    assert_eq!(asks.collect::<Vec<_>>(), [&second], "only what still waits");
    settle(on_second);
    assert_eq!(over(&mut mac), Some(second.tag));
    hub.untell("t");
}

#[test]
fn an_ask_in_a_deleted_chat_isnt_told_again() {
    let hub = hub(&scratch("macs-deleted"));
    let from = hub.listen("desk", None).from;
    for thread in ["t1", "t2"] {
        let thread = thread.to_owned();
        let tag = thread.clone();
        let alert = Alert {
            tag,
            thread,
            ..Alert::default()
        };
        lock(&hub.areas.macs.macs).keep(alert, now());
    }
    hub.untell("t1");
    assert_eq!(tags(&hub.listen("desk", Some(from)).missed), ["t2"]);
}

#[test]
fn a_mac_left_open_on_a_chat_doesnt_keep_its_replies_from_the_phones() {
    let dir = scratch("macs-idle");
    seed(&dir, "t", "");
    let hub = hub(&dir);
    let viewed = || lock(&hub.live("t").unwrap()).viewed(&hub);
    let mac = hub.subscribe_mac("t", "").unwrap();
    assert!(
        !viewed(),
        "its stream is open whether or not anyone is there"
    );
    hub.mac_here("desk", Some(here(false, Some("t"))));
    assert!(viewed(), "the chat is in front of the owner");
    assert!(!hub.mac_in_use(now()), "it shows no alerts");
    hub.mac_here("desk", Some(here(true, Some("other"))));
    assert!(!viewed());
    hub.mac_here("desk", Some(here(true, Some("t"))));
    assert!(!hub.mac_shows("t", now() + LEASE), "it stopped saying so");
    hub.mac_here("desk", None);
    assert!(!viewed());
    let phone = hub.subscribe("t", "").unwrap();
    assert!(viewed(), "a phone streams only the chat on its screen");
    drop(phone);
    assert!(!viewed());
    drop(mac);
    assert!(!viewed());
}
