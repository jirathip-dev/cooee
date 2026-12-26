use std::sync::Arc;

use cooee_core::shed_proto::Method;
use shed_client::fake::Server;

use super::super::super::*;
use super::{divided, done, reply, starts, summing, told, until};

fn named(server: &Server, method: Method) -> Vec<String> {
    let seen = server.seen();
    let calls = seen.iter().filter(|(m, _)| *m == method);
    calls
        .filter_map(|(_, p)| p["name"].as_str().map(str::to_owned))
        .collect()
}

fn summed(name: &str) -> (Arc<Hub>, Server, String) {
    let (hub, server, summary) = summing(name);
    starts(&server);
    reply(&server, "Book the hotel", "end_turn");
    done(&server, "end_turn");
    (hub, server, told(summary).unwrap())
}

#[test]
fn a_chat_closed_while_its_fresh_session_starts_stays_closed() {
    for with in [true, false] {
        let (hub, server, summary) = summed(&format!("fresh-closed-{with}"));
        let summary = with.then_some(summary);
        server.hold(Method::Run, None);
        let renewing = Arc::clone(&hub);
        let renewed =
            std::thread::spawn(move || renewing.renew("t", &Recipe::default(), summary.as_deref()));
        until(|| !named(&server, Method::Run).is_empty());
        hub.close("t").unwrap();
        server.release(Method::Run, None);
        let why = renewed.join().unwrap().unwrap_err().to_string();
        assert!(why.contains("closed"), "{why}");
        let (meta, turn) = hub.thread("t").unwrap();
        assert_eq!(
            (meta.terminal.as_str(), turn.state.as_str()),
            ("cooee-t", "ended")
        );
        assert!(meta.closed && !divided(&hub));
        let fresh = named(&server, Method::Run);
        let closed = named(&server, Method::Kill);
        assert!(fresh.iter().all(|t| closed.contains(t)), "{closed:?}");
    }
}

#[test]
fn a_fresh_session_that_comes_while_its_chat_closes_is_closed_too() {
    let (hub, server, summary) = summed("fresh-closing");
    server.hold(Method::Kill, Some("cooee-t"));
    let closing = Arc::clone(&hub);
    let closed = std::thread::spawn(move || closing.close("t"));
    until(|| !named(&server, Method::Kill).is_empty());
    let renewing = Arc::clone(&hub);
    let renewed =
        std::thread::spawn(move || renewing.renew("t", &Recipe::default(), Some(&summary)));
    until(|| hub.thread("t").unwrap().0.terminal != "cooee-t");
    server.release(Method::Kill, Some("cooee-t"));
    closed.join().unwrap().unwrap();
    renewed.join().unwrap().unwrap();
    let meta = hub.thread("t").unwrap().0;
    assert!(meta.closed);
    assert!(named(&server, Method::Kill).contains(&meta.terminal));
}
