use cooee_core::{
    routines::runtime::Host,
    shed_proto::{Input, unframe},
};

use super::{
    lost::{given, idle, nightly, told},
    off::{emit, link, said, state},
    *,
};
use crate::hub::now;

const BILL: &str = "pay the bill";

fn answer_late(server: &Server) {
    let late = "cooee-computer: no answer in 10 s";
    server.fail(Method::Send, RpcError::new(ErrorCode::NoLink, late));
}

fn bot_answers(server: &Server, hub: &Hub, chat: &Thread) {
    let sent = last(server, Method::Send).unwrap();
    let frames = unframe(sent["text"].as_str().unwrap()).unwrap();
    let Input::Prompt(prompt) = &frames[0] else {
        panic!("{frames:?}")
    };
    let turn = json!({ "event": "turn", "prompt": prompt });
    emit(server, hub, chat, turn);
    let reply = json!({ "event": "reply", "text": "paid", "stop_reason": "end_turn" });
    emit(server, hub, chat, reply);
}

fn queue(hub: &Hub, chat: &Thread) -> Vec<String> {
    let queue = hub.thread(&chat.id).unwrap().0.queue;
    queue.into_iter().map(|q| q.text).collect()
}

#[test]
fn a_queued_message_the_bot_took_before_the_link_failed_is_given_once() {
    let (server, hub, chat) = idle("late-queue");
    answer_late(&server);
    Host::queue_as(&*hub, &chat.id, (BILL, "k1"), &nightly()).ok();
    assert_eq!(given(&server, BILL).len(), 1);
    bot_answers(&server, &hub, &chat);
    assert_eq!(told(&hub, &chat, BILL), 1);
    assert_eq!(queue(&hub, &chat), Vec::<String>::new());

    link(&server);
    hub.watch(now() + 60 * 60_000);
    assert_eq!(given(&server, BILL).len(), 1);
    Host::queue_as(&*hub, &chat.id, ("the news", "k2"), &nightly()).unwrap();
    until(|| told(&hub, &chat, "the news") == 1);
}

#[test]
fn a_message_waiting_behind_a_turn_is_not_given_again_after_a_late_answer() {
    let (server, hub, chat) = idle("late-behind");
    "working".clone_into(&mut lock(&hub.live(&chat.id).unwrap()).chat.turn.state);
    hub.queue(&chat.id, BILL, "k1", &[], None).unwrap();
    answer_late(&server);
    "done".clone_into(&mut lock(&hub.live(&chat.id).unwrap()).chat.turn.state);
    hub.watch(now());
    assert_eq!(queue(&hub, &chat), [BILL]);
    bot_answers(&server, &hub, &chat);
    assert_eq!(queue(&hub, &chat), Vec::<String>::new());

    link(&server);
    hub.watch(now() + 60 * 60_000);
    let times = (given(&server, BILL).len(), told(&hub, &chat, BILL));
    assert_eq!(times, (1, 1));
}

#[test]
fn an_owners_message_with_a_late_answer_shows_in_the_chat_and_a_retry_gives_it_no_second_time() {
    let (server, hub, chat) = idle("late-owner");
    answer_late(&server);
    let again = || hub.send(&chat.id, BILL, "k1", &[], None);
    let sent = again();
    assert!(matches!(sent, Err(HubError::Unsure(_))), "{sent:?}");
    link(&server);
    let early = again();
    assert!(matches!(early, Err(HubError::Stale(_))), "{early:?}");
    bot_answers(&server, &hub, &chat);
    assert_eq!(told(&hub, &chat, BILL), 1);
    again().unwrap();
    let times = (given(&server, BILL).len(), told(&hub, &chat, BILL));
    assert_eq!(times, (1, 1));
}

#[test]
fn a_queued_message_with_no_sign_of_the_bot_taking_it_waits_for_the_owner() {
    let (server, hub, chat) = idle("late-never");
    "working".clone_into(&mut lock(&hub.live(&chat.id).unwrap()).chat.turn.state);
    hub.queue(&chat.id, BILL, "k1", &[], None).unwrap();
    answer_late(&server);
    "done".clone_into(&mut lock(&hub.live(&chat.id).unwrap()).chat.turn.state);
    hub.watch(now());
    link(&server);
    hub.watch(now() + 6_000);
    hub.watch(now() + 60 * 60_000);
    assert_eq!(given(&server, BILL).len(), 1);
    assert_eq!(queue(&hub, &chat), [BILL]);
    let lines = said(&hub, &chat);
    assert!(lines[0].contains("may not have reached"), "{lines:?}");
    assert_eq!(state(&hub, &chat), "done");

    hub.unqueue(&chat.id, "k1", true).unwrap();
    let times = (given(&server, BILL).len(), told(&hub, &chat, BILL));
    assert_eq!(times, (2, 1));
}
