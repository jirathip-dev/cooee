use std::{thread, time::Duration};

use cooee_core::{Config, Providers, chief};

use super::{
    sure::{caught_up, report},
    *,
};
use crate::hub::tests::{alive, hub_with};

const WHY: &str = "X stopped: signed out";

fn first_taken_during_another_send(hub: &Arc<Hub>, server: &Server, then: impl FnOnce()) {
    server.hold(Method::Send, None);
    thread::scope(|s| {
        let other = s.spawn(|| hub.send("t", "and a car", "r2", &[], None));
        until(|| calls(server, Method::Send).len() == 1);
        took(server, PROMPT);
        until(|| !lock(&hub.live("t").unwrap()).held.is_empty());
        then();
        server.release(Method::Send, None);
        other.join().unwrap().unwrap();
    });
    until(|| said(hub, "t") == ["and a car", "book the hotel"]);
    until(|| !lock(&hub.live("t").unwrap()).reach.starting);
    assert_eq!(turn(hub).0, "working");
    assert_eq!(calls(server, Method::Send).len(), 1);
    assert_eq!(hub.store.load("t").unwrap().first, None);
}

#[test]
fn a_restart_offers_no_retry_while_an_event_that_proves_the_message_is_held() {
    let dir = scratch("held-left");
    left_after(&dir, None, &[PROMPT]);
    let server = shed();
    terminal(&server);
    let hub = hub_on(&dir, &server);
    first_taken_during_another_send(&hub, &server, || {
        serve(&hub, &dir, &server);
        hub.finish_starts();
        assert_eq!(turn(&hub).0, "connecting");
        hub.retry("t", Recipe::default(), "X").unwrap();
    });
}

#[test]
fn a_retry_waits_for_another_send_and_the_events_held_behind_it() {
    let dir = scratch("held-retry");
    left_after(&dir, None, &[PROMPT]);
    let server = shed();
    terminal(&server);
    let hub = reopened(&dir, &server);
    until(|| turn(&hub).0 == "unconnected");
    first_taken_during_another_send(&hub, &server, || {
        hub.retry("t", Recipe::default(), "X").unwrap();
        assert_eq!(turn(&hub).0, "connecting");
        cooee_core::clock::sleep(Duration::from_millis(300));
        assert_eq!(calls(&server, Method::Send).len(), 1, "it waits");
    });
}

#[test]
fn a_first_message_that_names_a_bot_is_not_handed_over_when_sent_again() {
    let dir = scratch("held-mention");
    for (id, more) in [
        ("leto", "mode = \"hand-off\"\n"),
        (chief::ID, "role = \"chief\"\n"),
    ] {
        let toml = dir.join("config/agents").join(id).join("agent.toml");
        fs::create_dir_all(toml.parent().unwrap()).unwrap();
        fs::write(&toml, format!("name = \"{id}\"\nagent = \"x\"\n{more}")).unwrap();
    }
    left(&dir, Some(WHY));
    let store = Store::open(&dir.join("data")).unwrap();
    let mut thread = store.load("t").unwrap();
    chief::ID.clone_into(&mut thread.profile);
    "@leto book a table".clone_into(&mut thread.first.as_mut().unwrap().message.text);
    store.save(&thread).unwrap();
    drop(store);
    let config = Config {
        path: Some(dir.join("config/config.toml")),
        ..Config::default()
    };
    let server = shed();
    alive(&server, NAME);
    let hub = hub_with(&dir, &server, Providers::default(), &config);
    let sent = hub.send("t", "@leto book a table", "r1", &[], None);
    assert!(matches!(sent, Err(HubError::Stale(_))), "{sent:?}");
    let queued = hub.queue("t", "@leto book a table", "r1", &[], None);
    assert!(matches!(queued, Err(HubError::Stale(_))), "{queued:?}");
    let items = hub.slice("t", None, 50, 0).unwrap().items;
    assert!(items.is_empty(), "{items:?}");
    assert_eq!(hub.list().len(), 1, "nothing was handed over");
    let hub = hub_with(&dir, &server, Providers::default(), &config);
    let kept = hub.slice("t", None, 50, 0).unwrap().pending;
    assert_eq!(kept.unwrap().text, "@leto book a table");
}

#[test]
fn a_late_state_from_shed_leaves_retry_offered() {
    let dir = scratch("held-late");
    left_after(&dir, Some(WHY), &[PROMPT]);
    let server = shed();
    terminal(&server);
    let hub = reopened(&dir, &server);
    let failed = ("unconnected".to_owned(), Some(WHY.to_owned()));
    until(|| turn(&hub) == failed);
    for state in ["working", "waiting-approval", "rate-limited", "error"] {
        report(&server, state);
        caught_up(&hub, &server);
        assert_eq!(turn(&hub), failed, "{state}");
    }
    report(&server, "working");
    took(&server, PROMPT);
    until(|| turn(&hub) == ("working".to_owned(), None));
    assert_eq!(said(&hub, "t"), ["book the hotel"]);
    assert_eq!(calls(&server, Method::Send).len(), 0);
}

#[test]
fn an_agent_started_again_still_offers_retry_for_the_first_message() {
    let dir = scratch("held-restart");
    left(&dir, Some(WHY));
    let server = shed();
    let hub = reopened(&dir, &server);
    hub.restart("t", &Recipe::default()).unwrap();
    assert_eq!(turn(&hub), ("unconnected".to_owned(), Some(WHY.to_owned())));
    hub.retry("t", Recipe::default(), "X").unwrap();
    until(|| said(&hub, "t") == ["book the hotel"]);
}

#[test]
fn send_now_never_goes_before_the_first_message() {
    let dir = scratch("held-now");
    left_after(&dir, None, &[PROMPT]);
    let server = shed();
    terminal(&server);
    let hub = reopened(&dir, &server);
    until(|| turn(&hub).0 == "unconnected");
    hub.queue("t", "and a car", "r2", &[], None).unwrap();
    let now = hub.unqueue("t", "r2", true);
    assert!(matches!(now, Err(HubError::Stale(_))), "{now:?}");
    assert_eq!(calls(&server, Method::Send).len(), 0);
    let queue = hub.store.load("t").unwrap().queue;
    assert_eq!((queue.len(), queue[0].random_id.as_str()), (1, "r2"));
    hub.retry("t", Recipe::default(), "X").unwrap();
    until(|| said(&hub, "t") == ["book the hotel"]);
    assert_eq!(hub.unqueue("t", "r2", true).unwrap(), []);
    assert_eq!(said(&hub, "t"), ["book the hotel", "and a car"]);
}
