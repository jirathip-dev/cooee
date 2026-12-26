use cooee_core::{Body, Failure, Item, routines::Went};

use super::{Hub, HubError, ask::sent_as, live::Live, lock, queue::on_its_way};

const SETTLING: u64 = 60_000;

fn failed(why: &str) -> Went {
    Went::Failed {
        why: why.to_owned(),
    }
}

fn stopped(i: &Item) -> bool {
    matches!(&i.body, Body::Agent { stop_reason, .. } if stop_reason == "cancelled")
}

fn over(live: &Live, asked: &Item, after: &[Item], now: u64) -> Went {
    let next = |i: &Item| matches!(i.body, Body::You { aside: false, .. });
    let mine = after.iter().position(next).unwrap_or(after.len());
    let (mine, later) = after.split_at(mine);
    let replied = |i: &Item| match i.body {
        Body::Agent { .. } => i.speaker.is_empty(),
        Body::File(_) | Body::Card(_) => true,
        _ => false,
    };
    let reply = mine.iter().rev().find(|i| replied(i));
    let turn = &live.chat.turn;
    if later.is_empty() {
        if let Some(f) = Failure::of(turn, &live.chat.items) {
            return Went::Failed { why: f.why };
        }
        let busy = ["working", "connecting", "blocked"].contains(&turn.state.as_str());
        let quiet = turn.state.is_empty() || now < asked.at.saturating_add(SETTLING);
        if busy || (reply.is_none() && quiet) {
            return Went::Running;
        }
        return reply.map_or(Went::Done, |i| {
            if stopped(i) {
                failed("it was stopped")
            } else {
                Went::Done
            }
        });
    }
    match reply {
        Some(i) if stopped(i) => failed("it was stopped"),
        Some(_) => Went::Done,
        None => failed("it gave no reply"),
    }
}

fn went(live: &Live, key: &str, now: u64) -> Went {
    let waits = live.meta.queue.iter().chain(live.pending());
    let waits = waits.into_iter().any(|q| q.random_id == key) || on_its_way(live, key).is_err();
    let items = &live.chat.items;
    let at = items.iter().position(|i| sent_as(i, key));
    let Some((asked, after)) = at.and_then(|at| items.get(at..)?.split_first()) else {
        let broke = Failure::of(&live.chat.turn, items);
        return match broke.filter(|_| live.pending().is_some()) {
            Some(f) => Went::Failed { why: f.why },
            None if waits => Went::Running,
            None => failed("it was taken out of the queue"),
        };
    };
    over(live, asked, after, now)
}

impl Hub {
    pub(super) fn went(&self, id: &str, key: &str, now: u64) -> Went {
        match self.live(id) {
            Ok(live) => went(&lock(&live), key, now),
            Err(HubError::NoThread(_)) => failed("its chat is gone"),
            Err(_) => Went::Running,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use cooee_core::shed_proto::{EventKind, Method};
    use serde_json::{Value, json};

    use super::super::tests::{event, followed, hub, scratch, seed, state};
    use super::*;
    use crate::hub::now;

    const MIN: u64 = 60_000;

    static OPENED: AtomicUsize = AtomicUsize::new(0);

    fn you(id: u64, key: &str) -> Value {
        json!({ "id": id, "at": id, "seq": id, "kind": "you", "text": "go", "random_id": key })
    }

    fn agent(id: u64, stop: &str) -> Value {
        json!({ "id": id, "at": id, "seq": id, "kind": "agent", "text": "ok", "stop_reason": stop })
    }

    fn opened(name: &str, items: &[Value], turn: (&str, Option<&str>)) -> Arc<Hub> {
        let nth = OPENED.fetch_add(1, Ordering::Relaxed);
        let dir = scratch(&format!("went-{name}-{nth}"));
        let lines: Vec<String> = items.iter().map(|i| format!("{i}\n")).collect();
        seed(&dir, "a", &lines.concat());
        let hub = hub(&dir);
        {
            let live = hub.live("a").unwrap();
            let mut l = lock(&live);
            turn.0.clone_into(&mut l.chat.turn.state);
            l.chat.turn.note = turn.1.map(str::to_owned);
        }
        hub
    }

    fn after(name: &str, items: &[Value], turn: (&str, Option<&str>)) -> Went {
        opened(name, items, turn).went("a", "r", 2 * MIN)
    }

    #[test]
    fn a_run_is_done_with_its_reply_and_running_until_then() {
        let asked = [you(1, "r")];
        let replied = [you(1, "r"), agent(2, "end_turn")];
        for state in ["", "working", "blocked", "connecting"] {
            assert_eq!(after("done", &asked, (state, None)), Went::Running);
        }
        assert_eq!(after("done", &replied, ("working", None)), Went::Running);
        assert_eq!(after("done", &replied, ("done", None)), Went::Done);
        assert_eq!(after("done", &replied, ("", None)), Went::Done);
        assert_eq!(after("done", &asked, ("done", None)), Went::Done);
        let hub = opened("done", &asked, ("done", None));
        assert_eq!(hub.went("a", "r", 2), Went::Running, "just sent");
    }

    #[test]
    fn a_run_that_broke_says_why() {
        let asked = [you(1, "r")];
        let why = |items: &[Value], turn| match after("broke", items, turn) {
            Went::Failed { why } => why,
            other => panic!("{other:?}"),
        };
        assert_eq!(why(&asked, ("error", Some("signed out"))), "Signed out.");
        assert_eq!(why(&asked, ("ended", None)), "The agent stopped.");
        let cancelled = [you(1, "r"), agent(2, "cancelled")];
        assert_eq!(why(&cancelled, ("done", None)), "it was stopped");
        let next = [you(1, "r"), you(2, "s"), agent(3, "end_turn")];
        assert_eq!(why(&next, ("done", None)), "it gave no reply");
        assert_eq!(why(&[], ("done", None)), "it was taken out of the queue");
        let hub = opened("broke", &[], ("", None));
        assert_eq!(hub.went("gone", "r", 0), failed("its chat is gone"));
    }

    #[test]
    fn a_later_failure_in_the_chat_is_not_this_runs() {
        let items = [you(1, "r"), agent(2, "end_turn"), you(3, "s")];
        assert_eq!(after("later", &items, ("error", None)), Went::Done);
    }

    fn replied(stop: &str) -> EventKind {
        EventKind::Reply {
            text: "ok".to_owned(),
            stop_reason: stop.to_owned(),
        }
    }

    fn steered(name: &str) -> (Arc<Hub>, shed_client::fake::Server) {
        let dir = scratch(&format!("went-{name}"));
        seed(&dir, "t", "");
        let (hub, server) = followed("cooee-t", &dir);
        server.answer(Method::Send, json!({}));
        hub.queue_as("t", ("go", "r"), &[], (None, None)).unwrap();
        hub.apply(event("t", 1, state("working", None)));
        hub.queue("t", "and this", "s", &[], None).unwrap();
        let went = || hub.went("t", "r", now() + 2 * MIN);
        assert_eq!(went(), Went::Running);
        assert_eq!(hub.unqueue("t", "s", true).unwrap(), []);
        assert_eq!(went(), Went::Running, "the turn still works");
        (hub, server)
    }

    #[test]
    fn a_message_sent_into_the_run_leaves_it_running_until_the_reply() {
        let ends = [
            ("end_turn", Went::Done),
            ("cancelled", failed("it was stopped")),
        ];
        for (stop, went) in ends {
            let (hub, _server) = steered(&format!("steered-{stop}"));
            hub.apply(event("t", 2, replied(stop)));
            assert_eq!(hub.went("t", "r", now() + 2 * MIN), went);
            hub.queue("t", "next", "n", &[], None).unwrap();
            hub.apply(event("t", 3, state("error", None)));
            assert_eq!(hub.went("t", "r", now() + 2 * MIN), went, "a later turn");
        }
    }

    #[test]
    fn a_run_that_breaks_after_a_message_was_sent_into_it_says_why() {
        let (hub, _server) = steered("steered-broke");
        hub.apply(event("t", 2, state("error", Some("signed out"))));
        assert_eq!(hub.went("t", "r", now()), failed("Signed out."));
        hub.queue("t", "next", "n", &[], None).unwrap();
        hub.apply(event("t", 3, state("working", None)));
        assert_eq!(hub.went("t", "r", now()), failed("it gave no reply"));
    }

    #[test]
    fn a_question_to_another_bot_and_its_answer_are_not_the_runs() {
        let mut ask = you(2, "s");
        ask["aside"] = json!(true);
        let mut answer = agent(3, "cancelled");
        answer["speaker"] = json!("leto");
        let asked = [you(1, "r"), ask, answer];
        assert_eq!(after("aside", &asked, ("working", None)), Went::Running);
        let replied = [&asked[..], &[agent(4, "end_turn")]].concat();
        assert_eq!(after("aside", &replied, ("done", None)), Went::Done);
        let late = [you(1, "r"), agent(2, "end_turn"), asked[2].clone()];
        assert_eq!(after("aside", &late, ("done", None)), Went::Done);
    }
}
