use super::*;
use crate::hub::tests::text;

const DOUBT: &str = "X stopped: no answer";

fn start_again(hub: &Arc<Hub>) {
    let first = ("book the hotel", "r1", [].as_slice());
    let id = hub.create_later(("x", "X"), Path::new(""), first, Recipe::default());
    assert_eq!(id.unwrap(), "t");
}

pub(super) fn caught_up(hub: &Hub, server: &Server) {
    let seq = server.with(|w| w.emit(NAME, text("mark")));
    until(|| lock(&hub.live("t").unwrap()).applied >= seq);
}

pub(super) fn report(server: &Server, state: &str) {
    let state = Reported {
        state: state.to_owned(),
        ..Reported::default()
    };
    server.with(|w| w.report(NAME, state)).unwrap();
}

fn photo(name: &str) -> Upload {
    Upload {
        name: name.to_owned(),
        data: name.as_bytes().to_vec(),
    }
}

#[test]
fn a_start_sent_again_never_repeats_a_message_that_may_have_arrived() {
    let dir = scratch("sure-again");
    left_after(&dir, None, &[PROMPT]);
    let server = shed();
    terminal(&server);
    let hub = reopened(&dir, &server);
    until(|| turn(&hub).0 == "unconnected");
    start_again(&hub);
    let same = hub.start(
        "x",
        Path::new(""),
        "book the hotel",
        "r1",
        &Recipe::default(),
    );
    assert_eq!(same.unwrap(), "t");
    let sent = hub.send("t", "book the hotel", "r1", &[], None);
    assert!(matches!(sent, Err(HubError::Stale(_))), "{sent:?}");
    let queued = hub.queue("t", "book the hotel", "r1", &[], None);
    assert!(matches!(queued, Err(HubError::Stale(_))), "{queued:?}");
    assert_eq!(turn(&hub).0, "unconnected", "it still waits for Retry");
    assert_eq!(calls(&server, Method::Send).len(), 0);
    hub.retry("t", Recipe::default(), "X").unwrap();
    until(|| said(&hub, "t") == ["book the hotel"]);
    start_again(&hub);
    assert_eq!(calls(&server, Method::Send).len(), 1);
}

#[test]
fn a_start_sent_again_leaves_a_failed_one_to_retry() {
    let dir = scratch("sure-failed");
    left(&dir, Some("X stopped: signed out"));
    let server = shed();
    let hub = reopened(&dir, &server);
    start_again(&hub);
    assert_eq!(turn(&hub).0, "unconnected");
    assert_eq!(calls(&server, Method::Run).len(), 0);
}

#[test]
fn a_message_that_arrived_while_cooee_was_down_is_shown_though_its_send_had_failed() {
    for (n, gone) in [false, true].into_iter().enumerate() {
        let dir = scratch(&format!("sure-late-{n}"));
        left_after(&dir, Some(DOUBT), &[PROMPT]);
        let server = shed();
        terminal(&server);
        took(&server, PROMPT);
        if gone {
            server.with(|w| w.exit(NAME, 0)).unwrap();
            let lost = RpcError::new(ErrorCode::NoSuchTerminal, NAME);
            server.fail(Method::Get, lost);
        }
        let hub = hub_on(&dir, &server);
        until(|| said(&hub, "t") == ["book the hotel"]);
        let state = if gone { "ended" } else { "working" };
        until(|| turn(&hub).0 == state);
        assert_eq!(hub.store.load("t").unwrap().first, None);
        assert_eq!(calls(&server, Method::Send).len(), 0);
    }
}

#[test]
fn a_failed_send_offers_retry_only_after_sheds_events_are_read() {
    let dir = scratch("sure-order");
    left_after(&dir, Some(DOUBT), &[PROMPT]);
    let server = shed();
    terminal(&server);
    report(&server, "done");
    let hub = hub_on(&dir, &server);
    caught_up(&hub, &server);
    assert_eq!(turn(&hub).0, "connecting");
    report(&server, "working");
    caught_up(&hub, &server);
    hub.retry("t", Recipe::default(), "X").unwrap();
    assert!(lock(&hub.live("t").unwrap()).reach.left, "not known yet");
    serve(&hub, &dir, &server);
    until(|| turn(&hub) == ("unconnected".to_owned(), Some(DOUBT.to_owned())));
    hub.retry("t", Recipe::default(), "X").unwrap();
    until(|| said(&hub, "t") == ["book the hotel"]);
}

#[test]
fn another_photo_does_not_prove_that_the_first_one_arrived() {
    let (dir, later) = (scratch("sure-photo"), scratch("sure-photo-later"));
    left_after(&dir, None, &[""]);
    let store = Store::open(&dir.join("data")).unwrap();
    let mut thread = store.load("t").unwrap();
    let first = thread.first.as_mut().unwrap();
    first.message.text.clear();
    first.message.files = vec!["1-0-one.png".to_owned()];
    store.save(&thread).unwrap();
    drop(store);
    let server = shed();
    terminal(&server);
    let hub = reopened(&dir, &server);
    until(|| turn(&hub).0 == "unconnected");
    server.handle(Method::Send, |w, _| {
        let (prompt, agent) = (String::new(), Vec::new());
        w.emit(NAME, EventKind::Turn { prompt, agent });
        Ok(json!({}))
    });
    hub.send("t", "", "r2", &[photo("two.png")], None).unwrap();
    caught_up(&hub, &server);
    let waits = |hub: &Hub| {
        let shown = hub.slice("t", None, 50, 0).unwrap();
        let sent = shown.items.iter().filter_map(|i| match &i.body {
            Body::You { random_id, .. } => Some(random_id.clone()),
            _ => None,
        });
        (sent.collect::<Vec<_>>(), shown.pending.is_some())
    };
    assert_eq!(waits(&hub), (vec!["r2".to_owned()], true));

    copy(&dir.join("data/threads"), &later.join("data/threads"));
    for db in fs::read_dir(dir.join("data")).unwrap() {
        let db = db.unwrap();
        if db.path().is_file() {
            fs::copy(db.path(), later.join("data").join(db.file_name())).unwrap();
        }
    }
    let hub = reopened(&later, &server);
    caught_up(&hub, &server);
    until(|| turn(&hub).0 == "unconnected");
    assert_eq!(waits(&hub), (vec!["r2".to_owned()], true));
}

#[test]
fn a_message_shed_refused_is_no_other_message() {
    let dir = scratch("sure-refused");
    left_after(&dir, None, &["book the hotel"]);
    let server = shed();
    terminal(&server);
    let hub = reopened(&dir, &server);
    until(|| turn(&hub).0 == "unconnected");
    server.fail(Method::Send, RpcError::new(ErrorCode::Limit, "too long"));
    let sent = hub.send("t", "book the hotel", "r2", &[], None);
    assert!(sent.is_err(), "{sent:?}");
    took(&server, "book the hotel");
    until(|| said(&hub, "t") == ["book the hotel"]);
    assert_eq!(hub.store.load("t").unwrap().first, None);
}

#[test]
fn a_queued_message_never_goes_before_the_first_one() {
    let dir = scratch("sure-queue");
    left_after(&dir, None, &[PROMPT]);
    let server = shed();
    terminal(&server);
    let hub = hub_on(&dir, &server);
    hub.queue("t", "and a car", "r2", &[], None).unwrap();
    report(&server, "done");
    caught_up(&hub, &server);
    hub.watch(now() + 60_000);
    assert_eq!(calls(&server, Method::Send).len(), 0);
    serve(&hub, &dir, &server);
    until(|| turn(&hub).0 == "unconnected");
    report(&server, "done");
    caught_up(&hub, &server);
    hub.watch(now() + 60_000);
    assert_eq!(turn(&hub).0, "unconnected", "Retry is still offered");
    report(&server, "error");
    caught_up(&hub, &server);
    hub.watch(now() + 60_000);
    assert_eq!(calls(&server, Method::Send).len(), 0);
    hub.retry("t", Recipe::default(), "X").unwrap();
    until(|| said(&hub, "t") == ["book the hotel"]);
    report(&server, "done");
    until(|| said(&hub, "t") == ["book the hotel", "and a car"]);
    assert_eq!(calls(&server, Method::Send).len(), 2);
}
