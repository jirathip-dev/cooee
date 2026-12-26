use std::sync::Arc;

use cooee_core::shed_proto::Method;
use shed_client::fake::Server;

use super::super::{super::*, Refresh};
use super::{divided, done, reply, starts, summing, told, until};

fn given(server: &Server, prompt: &str) -> Vec<String> {
    let seen = server.seen();
    let sends = seen.iter().filter(|(m, _)| *m == Method::Send);
    let mine = sends.filter(|(_, p)| p["text"].as_str().unwrap().contains(prompt));
    mine.map(|(_, p)| p["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_message_queued_during_the_summary_goes_to_the_fresh_session() {
    let (hub, server, summary) = summing("fresh-queued");
    starts(&server);
    hub.queue("t", "Next request", "q1", &[], None).unwrap();
    reply(&server, "Book the hotel", "end_turn");
    until(|| hub.thread("t").unwrap().1.state == "done");
    hub.queue("t", "And another", "q2", &[], None).unwrap();
    hub.watch(now());
    done(&server, "end_turn");
    let summary = told(summary).unwrap();
    hub.watch(now());
    assert_eq!(hub.thread("t").unwrap().0.queue.len(), 2);
    assert_eq!(given(&server, "Next request").len(), 0);
    hub.renew("t", &Recipe::default(), Some(&summary)).unwrap();
    hub.watch(now());
    until(|| !given(&server, "Next request").is_empty());
    let fresh = hub.thread("t").unwrap().0.terminal;
    assert_ne!(fresh, "cooee-t");
    assert_eq!(given(&server, "Next request"), [fresh]);
}

#[test]
fn a_queued_message_goes_on_when_there_is_no_summary() {
    let (hub, server, summary) = summing("fresh-queued-unsaid");
    hub.queue("t", "Next request", "q1", &[], None).unwrap();
    reply(&server, "", "cancelled");
    assert!(told(summary).is_err());
    hub.watch(now());
    until(|| given(&server, "Next request") == ["cooee-t"]);
}

#[test]
fn a_message_sent_while_the_fresh_session_starts_keeps_the_old_one() {
    let (hub, server, summary) = summing("fresh-overtaken");
    starts(&server);
    reply(&server, "Book the hotel", "end_turn");
    done(&server, "end_turn");
    let summary = told(summary).unwrap();
    server.hold(Method::Run, None);
    let renewing = Arc::clone(&hub);
    let renewed =
        std::thread::spawn(move || renewing.renew("t", &Recipe::default(), Some(&summary)));
    until(|| server.seen().iter().any(|(m, _)| *m == Method::Run));
    hub.send("t", "good morning", "m1", &[], None).unwrap();
    server.release(Method::Run, None);
    assert!(renewed.join().unwrap().is_err());
    assert_eq!(hub.thread("t").unwrap().0.terminal, "cooee-t");
    assert_eq!(given(&server, "good morning"), ["cooee-t"]);
    assert!(!divided(&hub));
    assert!(lock(&hub.live("t").unwrap()).reach.refresh == Refresh::No);
}
