use cooee_core::{
    routines::{Mark, Went, runtime::Host},
    shed_proto::{Event, EventKind},
};

use super::{
    off::{link, lose, lost_event, said, state, unlink},
    routines::with_scout,
    *,
};
use crate::hub::{now, tests::event};

fn answers(server: &Server) {
    link(server);
    server.handle(Method::Send, |w, p| {
        let name = p["name"].as_str().unwrap();
        if w.terminal(name)?.pid.is_none() {
            return Err(RpcError::new(ErrorCode::NoSuchTerminal, "it is gone"));
        }
        Ok(json!({}))
    });
}

pub(super) fn idle(name: &str) -> (Server, Arc<Hub>, Thread) {
    let server = shed_with_a_computer();
    let (dir, hub) = with_scout(name, &server);
    turn_on(&dir);
    answers(&server);
    let chat = start(&hub, &scout());
    until(|| state(&hub, &chat) == "working");
    "done".clone_into(&mut lock(&hub.live(&chat.id).unwrap()).chat.turn.state);
    (server, hub, chat)
}

pub(super) fn given(server: &Server, text: &str) -> Vec<String> {
    let seen = server.seen().into_iter();
    let given = seen.filter(|(m, p)| *m == Method::Send && p.to_string().contains(text));
    given
        .map(|(_, p)| p["name"].as_str().unwrap().to_owned())
        .collect()
}

fn runs(server: &Server) -> usize {
    let seen = server.seen();
    seen.iter().filter(|(m, _)| *m == Method::Run).count()
}

pub(super) fn told(hub: &Hub, chat: &Thread, text: &str) -> usize {
    let live = hub.live(&chat.id).unwrap();
    let live = lock(&live);
    let told = |b: &Body| matches!(b, Body::You { text: t, .. } if t == text);
    live.chat.items.iter().filter(|i| told(&i.body)).count()
}

fn settled(hub: &Hub, chat: &Thread) -> bool {
    let live = hub.live(&chat.id).unwrap();
    !lock(&live).reach.restarting
}

pub(super) fn nightly() -> Mark {
    Mark {
        id: "r-1".to_owned(),
        name: "nightly".to_owned(),
    }
}

pub(super) fn terminal(hub: &Hub, chat: &Thread) -> String {
    hub.thread(&chat.id).unwrap().0.terminal
}

#[test]
fn a_routine_in_an_idle_chat_starts_its_lost_bot_again_and_is_given_once() {
    let (server, hub, chat) = idle("lost-routine");
    lose(&server, &chat.terminal);
    Host::queue_as(&*hub, &chat.id, ("the news", "k1"), &nightly()).unwrap();
    until(|| told(&hub, &chat, "the news") == 1);
    let new = terminal(&hub, &chat);
    assert_ne!(new, chat.terminal);
    assert_eq!(machine(&new), Some("cooee-computer"));
    let tried = given(&server, "the news");
    assert_eq!(tried, [chat.terminal.clone(), new.clone()]);
    assert_eq!(last(&server, Method::Run).unwrap()["resume"], json!("s"));
    assert_eq!(hub.thread(&chat.id).unwrap().0.queue, []);
    assert_ne!(
        Host::went(&*hub, &chat.id, "k1"),
        Went::Failed {
            why: "it was taken out of the queue".to_owned()
        }
    );
    hub.watch(now() + 60 * 60_000);
    assert_eq!((runs(&server), given(&server, "the news").len()), (2, 2));
    assert_eq!(said(&hub, &chat), Vec::<String>::new());
}

#[test]
fn messages_that_meet_a_lost_bot_together_start_it_once_and_all_wait_their_turn() {
    let (server, hub, chat) = idle("lost-three");
    lose(&server, &chat.terminal);
    server.hold(Method::Run, None);
    for key in ["k1", "k2", "k3"] {
        Host::queue_as(&*hub, &chat.id, (key, key), &nightly()).unwrap();
    }
    let owner = std::thread::spawn({
        let (hub, id) = (Arc::clone(&hub), chat.id.clone());
        move || hub.restart(&id, &scout())
    });
    let live = hub.live(&chat.id).unwrap();
    until(|| Arc::strong_count(&lock(&live).reach.starts) == 3);
    server.release(Method::Run, None);
    owner.join().unwrap().unwrap();
    until(|| told(&hub, &chat, "k1") == 1);
    assert_eq!(runs(&server), 2);
    let kept = hub.thread(&chat.id).unwrap().0.queue;
    let kept: Vec<_> = kept.iter().map(|q| q.text.as_str()).collect();
    assert_eq!(kept, ["k2", "k3"]);
}

#[test]
fn a_message_is_kept_while_its_lost_bot_cant_start_and_the_chat_says_why_once() {
    let (server, hub, chat) = idle("lost-later");
    lose(&server, &chat.terminal);
    server.fail(
        Method::Exec,
        RpcError::new(ErrorCode::NoLink, "link down since 1798250000"),
    );
    Host::queue_as(&*hub, &chat.id, ("the news", "k1"), &nightly()).unwrap();
    let settled = || settled(&hub, &chat);
    until(|| said(&hub, &chat).len() == 1 && settled());
    let line = said(&hub, &chat).remove(0);
    assert!(line.contains("couldn't start again"), "{line}");
    assert!(line.contains("computer is off or still starting"), "{line}");
    hub.watch(now());
    assert_eq!(given(&server, "the news").len(), 1, "it waits first");
    hub.watch(now() + 31_000);
    until(|| given(&server, "the news").len() == 2 && settled());
    assert_eq!(said(&hub, &chat).len(), 1);
    assert_eq!(hub.thread(&chat.id).unwrap().0.queue.len(), 1);

    answers(&server);
    hub.watch(now() + 60 * 60_000);
    until(|| told(&hub, &chat, "the news") == 1);
    assert_eq!(hub.thread(&chat.id).unwrap().0.queue, []);
}

#[test]
fn a_message_queued_behind_a_turn_that_was_lost_goes_on_but_not_after_a_stop() {
    let (server, hub, chat) = idle("lost-turn");
    let queue = |key: &str| {
        "working".clone_into(&mut lock(&hub.live(&chat.id).unwrap()).chat.turn.state);
        hub.queue(&chat.id, key, key, &[], None).unwrap();
    };
    queue("and then");
    lose(&server, &chat.terminal);
    let lost: EventKind = serde_json::from_value(lost_event()).unwrap();
    hub.apply(Event {
        name: chat.terminal.clone(),
        ..event(&chat.id, 900, lost)
    });
    assert_eq!(state(&hub, &chat), "ended");
    hub.watch(now());
    until(|| told(&hub, &chat, "and then") == 1);
    assert_ne!(terminal(&hub, &chat), chat.terminal);

    queue("not this");
    unlink(&server);
    hub.watch(now());
    hub.cancel(&chat.id).unwrap();
    answers(&server);
    hub.watch(now() + 60 * 60_000);
    assert_eq!(state(&hub, &chat), "ended");
    assert_eq!(told(&hub, &chat, "not this"), 0);
}

#[test]
fn a_bot_asked_by_another_is_started_again_when_it_was_lost() {
    let (server, hub, chat) = idle("lost-asked");
    lose(&server, &chat.terminal);
    let sent = hub.send_on(&chat.id, ("what now?", "a1"), "[Chief]:");
    assert!(matches!(&sent.unwrap().body, Body::You { text, .. } if text == "what now?"));
    let given = given(&server, "[Chief]:");
    assert_eq!(given, [chat.terminal.clone(), terminal(&hub, &chat)]);
}

#[test]
fn a_chat_closed_while_its_bot_starts_again_leaves_no_bot_running() {
    let (server, hub, chat) = idle("lost-closed");
    lose(&server, &chat.terminal);
    let before = runs(&server);
    server.hold(Method::Run, None);
    Host::queue_as(&*hub, &chat.id, ("the news", "k1"), &nightly()).unwrap();
    until(|| runs(&server) > before);
    hub.close(&chat.id).unwrap();
    server.release(Method::Run, None);
    until(|| settled(&hub, &chat));
    assert_eq!(server.with(|w| w.terminals.len()), 0);
    assert_eq!(told(&hub, &chat, "the news"), 0);
}

#[test]
fn one_bad_answer_about_the_computer_leaves_the_chats_of_this_mac_live() {
    let server = shed_with_a_computer();
    let (dir, hub) = with_scout("lost-version", &server);
    let here = start(&hub, &scout());
    turn_on(&dir);
    link(&server);
    let there = hub.create("claude-acp", Path::new(""), "hello", "r2", &scout());
    let there = hub.thread(&there.unwrap()).unwrap().0;
    let odd = there.terminal.clone();
    server.handle(Method::Get, move |w, p| {
        let name = p["name"].as_str().unwrap();
        if name == odd {
            return Err(RpcError::new(ErrorCode::Version, "shed speaks 4, not 5"));
        }
        Ok(json!(w.terminal(name)?))
    });
    lock(&hub.live(&here.id).unwrap()).chat.turn.state.clear();
    hub.reattach().unwrap();
    assert_ne!(state(&hub, &here), "");

    server.fail(
        Method::Get,
        RpcError::new(ErrorCode::Version, "shed speaks 4"),
    );
    assert!(hub.reattach().is_err(), "this Mac's own shed still counts");
}
