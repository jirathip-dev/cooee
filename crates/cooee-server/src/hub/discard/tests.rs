use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use cooee_core::shed_proto::{ErrorCode, Method, RpcError};
use serde_json::json;

use super::super::{
    lock,
    tests::{hub_on, scratch},
};

fn kills(server: &shed_client::fake::Server, name: &str) -> usize {
    let seen = server.seen().into_iter();
    seen.filter(|(m, p)| *m == Method::Kill && p["name"] == name)
        .count()
}

#[test]
fn a_terminal_shed_cant_close_yet_is_closed_again_on_the_next_reattach() {
    let dir = scratch("discard-retry");
    let server = shed_client::fake::Server::start().unwrap();
    let hub = hub_on(&dir, server.socket().parent().unwrap());
    let tries = AtomicUsize::new(0);
    server.handle(Method::Kill, move |_, _| {
        if tries.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err(RpcError::new(ErrorCode::Internal, "down"));
        }
        Ok(json!({}))
    });
    hub.discard("cooee-gone-1");
    assert!(lock(&hub.discarded).contains("cooee-gone-1"));
    assert!(hub.reattach().is_ok());
    assert!(lock(&hub.discarded).is_empty());
    assert!(super::kept(&dir.join("data")).is_empty());
    // The hub's own reattach, when it connects, may be the one that closes it.
    assert!(kills(&server, "cooee-gone-1") >= 2);
}

#[test]
fn a_terminal_shed_will_never_close_is_dropped_not_retried() {
    let dir = scratch("discard-never");
    let server = shed_client::fake::Server::start().unwrap();
    let hub = hub_on(&dir, server.socket().parent().unwrap());
    server.handle(Method::Kill, |_, p| {
        Err(if p["name"] == "cooee-ended-1" {
            RpcError::new(ErrorCode::NoSuchTerminal, "no such terminal")
        } else {
            RpcError::new(ErrorCode::InvalidParams, "bad name")
        })
    });
    // A start that failed leaves a terminal that is often already gone.
    hub.discard("cooee-ended-1");
    hub.discard("cooee-bad-1");
    assert!(lock(&hub.discarded).is_empty());
    assert!(hub.reattach().is_ok());
    assert_eq!(kills(&server, "cooee-ended-1"), 1);
    assert_eq!(kills(&server, "cooee-bad-1"), 1);
}

#[test]
fn a_terminal_kept_to_close_is_closed_by_the_next_cooee_after_a_restart() {
    let dir = scratch("discard-restart");
    let server = shed_client::fake::Server::start().unwrap();
    let shed = server.socket().parent().unwrap();
    let down = Arc::new(AtomicBool::new(true));
    let link = Arc::clone(&down);
    server.handle(Method::Kill, move |_, _| {
        if link.load(Ordering::SeqCst) {
            return Err(RpcError::new(ErrorCode::NoLink, "link down"));
        }
        Ok(json!({}))
    });
    hub_on(&dir, shed).discard("cooee-left-1");
    assert!(super::kept(&dir.join("data")).contains("cooee-left-1"));
    let again = hub_on(&dir, shed);
    assert!(lock(&again.discarded).contains("cooee-left-1"));
    down.store(false, Ordering::SeqCst);
    assert!(again.reattach().is_ok());
    assert!(lock(&again.discarded).is_empty());
    assert!(super::kept(&dir.join("data")).is_empty());
}

#[test]
fn a_model_probes_terminal_shed_cant_close_yet_is_kept_to_close_again() {
    let dir = scratch("discard-probe");
    let server = shed_client::fake::Server::start().unwrap();
    let hub = hub_on(&dir, server.socket().parent().unwrap());
    server.handle(Method::Kill, |_, p| {
        if p["name"]
            .as_str()
            .is_some_and(|n| n.starts_with("cooee-models-"))
        {
            return Err(RpcError::new(ErrorCode::NoLink, "link down"));
        }
        Ok(json!({}))
    });
    // Even when its agent doesn't start, the probe's terminal is closed, or kept to close.
    server.fail(Method::Run, RpcError::new(ErrorCode::Internal, "no agent"));
    assert!(
        hub.probe("claude", "", &cooee_core::Launch::default())
            .is_err()
    );
    let kept = lock(&hub.discarded).clone();
    assert!(
        kept.iter().any(|t| t.starts_with("cooee-models-")),
        "{kept:?}: {:?}",
        server.seen()
    );
}
