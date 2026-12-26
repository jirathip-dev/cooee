use cooee_core::shed_proto::{EventKind, SteerOutcome};
use shed_client::fake::Server;

use super::super::{super::*, summary::ASK};
use super::{asking, divided, done, ends_unsaid, reply, starts, summing, told, turn, until};

fn steer(server: &Server, outcome: SteerOutcome) {
    let steer = EventKind::Steer {
        prompt: "Instead, give me the hotel address".to_owned(),
        id: None,
        outcome,
        reason: None,
    };
    server.with(|w| w.emit("cooee-t", steer));
}

#[test]
fn a_message_that_joins_the_summary_turn_calls_the_fresh_start_off() {
    ends_unsaid("fresh-joined", |_, server| {
        steer(server, SteerOutcome::Joined);
        reply(server, "123 Main Street", "end_turn");
        done(server, "end_turn");
    });
    let (hub, server, summary) = summing("fresh-joined-late");
    starts(&server);
    reply(&server, "Book the hotel", "end_turn");
    done(&server, "end_turn");
    let summary = told(summary).unwrap();
    steer(&server, SteerOutcome::Joined);
    let live = hub.live("t").unwrap();
    until(|| !lock(&live).reach.refresh.open());
    let renewed = hub.renew("t", &Recipe::default(), Some(&summary));
    assert!(renewed.is_err());
    assert_eq!(hub.thread("t").unwrap().0.terminal, "cooee-t");
    assert!(!divided(&hub));
}

#[test]
fn a_message_that_did_not_join_leaves_the_summary() {
    let (_hub, server, summary) = summing("fresh-not-joined");
    steer(&server, SteerOutcome::Failed);
    reply(&server, "Book the hotel", "end_turn");
    done(&server, "end_turn");
    assert_eq!(told(summary).unwrap(), "Book the hotel");
}

#[test]
fn a_turn_that_only_quotes_the_summary_prompt_gives_no_summary() {
    for (n, quote) in [format!("Explain this: {ASK}"), format!("{ASK} Why?")]
        .iter()
        .enumerate()
    {
        ends_unsaid(&format!("fresh-quoted-{n}"), |_, server| {
            server.with(|w| w.emit("cooee-t", turn(quote)));
            reply(server, "Unrelated answer", "end_turn");
            done(server, "end_turn");
        });
    }
}

#[test]
fn a_reply_not_known_to_be_the_summary_turns_ends_the_wait() {
    let (hub, server, summary) = asking("fresh-unknown");
    starts(&server);
    reply(&server, "Unrelated answer", "end_turn");
    let why = told(summary).unwrap_err();
    assert!(why.contains("ended without a summary"), "{why}");
    assert!(!divided(&hub));
}
