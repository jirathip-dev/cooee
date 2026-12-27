use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
};

use serde_json::json;

use super::{T0, call, call_tool, kept, method, oauth, pick, ran, sent, server, signed_in, tell};
use crate::{
    agents::Agent,
    connectors::{Allowed, Call, credential::Sent},
    mcp::{AuthKind, Pick, Server},
};

const BEFORE: u64 = 1_700_000_000_000;

fn refused() -> Sent {
    Sent {
        headers: vec!["Authorization: Bearer acc-1".to_owned()],
        expires: u64::MAX,
        sign_in: Some(String::new()),
    }
}

#[test]
fn a_401_refreshes_a_token_with_no_expiry_once_and_sends_the_call_again() {
    for (kind, path) in [("http", "/mcp"), ("sse", "/sse")] {
        let t = signed_in(kind, &oauth(u64::MAX), ("acc-2", "acc-2"));
        let s = server(kind, AuthKind::OAuth);
        for _ in 0..2 {
            assert_eq!(call(&t.c, &s).unwrap(), [ran()], "{kind}");
        }
        let (tries, posts) = if kind == "http" { (3, 0) } else { (2, 2) };
        assert_eq!(sent(&t.web, path), tries, "{kind}: refused, then let in");
        assert_eq!(sent(&t.web, "/messages"), posts, "{kind}");
        assert_eq!(sent(&t.web, "/token"), 1, "{kind}");
        assert!(kept(&t.data).contains("acc-2"));
    }
}

#[test]
fn a_401_from_a_builtins_api_refreshes_and_runs_the_tool_again() {
    let t = signed_in("builtin", &oauth(u64::MAX), ("acc-2", "acc-2"));
    let gmail = Server {
        name: "gmail".to_owned(),
        kind: "stdio".to_owned(),
        catalogue: true,
        enabled: true,
        ..Server::default()
    };
    let got = call_tool(&t.c, &gmail, "search_mail").unwrap();
    let result = &got[0]["result"];
    assert_eq!(result["isError"], false, "{got:?}");
    assert_eq!(result["content"][0]["text"], "No messages.");
    assert_eq!(sent(&t.web, "/token"), 1);
}

#[test]
fn a_second_401_is_the_answer() {
    let t = signed_in("twice", &oauth(u64::MAX), ("acc-9", "acc-2"));
    let got = call(&t.c, &server("http", AuthKind::OAuth)).unwrap();
    assert_eq!(
        got[0]["error"]["message"], "the server answered HTTP 401",
        "{got:?}"
    );
    assert_eq!((sent(&t.web, "/mcp"), sent(&t.web, "/token")), (2, 1));
}

#[test]
fn calls_refused_with_the_same_token_refresh_it_once() {
    let s = server("http", AuthKind::OAuth);
    let refused = refused();
    for seconds in [3600, 60, 1] {
        let t = signed_in("shared", &oauth(u64::MAX), ("acc-2", "acc-2"));
        t.service.grants.lock().unwrap()["expires_in"] = json!(seconds);
        for _ in 0..2 {
            let ((_, v), _) =
                t.c.credential(&s, ("main", ""), &|| T0, Some(&refused))
                    .unwrap();
            assert_eq!(v, "Bearer acc-2");
        }
        assert_eq!(sent(&t.web, "/token"), 1, "a token good for {seconds}s");
    }
}

#[test]
fn a_401_with_nothing_to_refresh_is_sent_once() {
    let pasted = json!({ "kind": "token", "value": "tok-1" });
    let t = signed_in("pasted", &pasted, ("acc-2", "acc-2"));
    let got = call(&t.c, &server("http", AuthKind::Token)).unwrap();
    assert_eq!(got[0]["error"]["message"], "the server answered HTTP 401");
    let once = json!({ "kind": "oauth", "access": "acc-1", "refresh": null, "expires": u64::MAX });
    let t = signed_in("no-refresh", &once, ("acc-2", "acc-2"));
    let e = call(&t.c, &server("http", AuthKind::OAuth)).unwrap_err();
    assert!(e.contains("needs sign-in"), "{e}");
    assert_eq!((sent(&t.web, "/mcp"), sent(&t.web, "/token")), (1, 0));
}

#[test]
fn an_allowed_write_is_sent_again_with_no_second_card_and_only_while_its_grant_holds() {
    for revoked in [false, true] {
        let t = signed_in("grant", &oauth(u64::MAX), ("acc-2", "acc-2"));
        let (gone, cards) = (Arc::new(AtomicBool::new(false)), AtomicUsize::new(0));
        let g = Arc::clone(&gone);
        *t.service.hook.lock().unwrap() =
            Some(Box::new(move || g.store(revoked, Ordering::SeqCst)));
        let check = |tool: &str| {
            assert_eq!(tool, "write");
            let held = !gone.load(Ordering::SeqCst);
            held.then_some(()).ok_or_else(|| "revoked".to_owned())
        };
        let raise = |_: &str, _: (String, String), allow: Allowed| {
            cards.fetch_add(1, Ordering::SeqCst);
            allow().map(drop)
        };
        let s = server("http", AuthKind::OAuth);
        let write = Call {
            thread: "t1",
            persona: &Agent::default(),
            pick: &pick(),
            server: &s,
            granted: &|| Ok((pick(), s.clone())),
            check: &check,
            raise: &raise,
        };
        let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                          "params": { "name": "write" } });
        let got = t.c.rpc(&write, &msg, &|| BEFORE).unwrap();
        if revoked {
            let error = json!({ "code": -32602, "message": "revoked" });
            assert_eq!(got[0]["error"], error, "{got:?}");
        } else {
            assert_eq!(got, [ran()]);
        }
        let tries = if revoked { 1 } else { 2 };
        assert_eq!(sent(&t.web, "/mcp"), tries, "revoked: {revoked}");
        assert_eq!(sent(&t.web, "/token"), 1);
        assert_eq!(cards.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn a_401_while_a_lost_session_is_made_again_refreshes_and_makes_it_with_the_new_token() {
    let hello = "initialize";
    let ready = "notifications/initialized";
    let run = "tools/call";
    for (dies_at, first) in [(hello, vec![run, hello]), (ready, vec![run, hello, ready])] {
        let t = signed_in("session", &oauth(u64::MAX), ("acc-1", "acc-2"));
        let s = server("http", AuthKind::OAuth);
        *t.service.session.lock().unwrap() = Some("s-1");
        let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": hello });
        assert_eq!(tell(&t.c, &s, &msg, &|| T0).unwrap(), [ran()]);
        t.web.seen.lock().unwrap().clear();
        *t.service.session.lock().unwrap() = Some("s-2");
        *t.service.dies_at.lock().unwrap() = dies_at;
        assert_eq!(call(&t.c, &s).unwrap(), [ran()], "{dies_at}");
        assert_eq!(sent(&t.web, "/token"), 1, "{dies_at}");
        let seen = t.web.seen.lock().unwrap();
        let mcp = seen.iter().filter(|s| s.url.ends_with("/mcp"));
        let methods: Vec<String> = mcp.map(method).collect();
        assert_eq!(methods, [first, vec![hello, ready, run]].concat());
    }
}

#[test]
fn a_call_is_not_sent_again_once_the_bots_account_or_the_server_changed() {
    let s = server("http", AuthKind::OAuth);
    let other = Pick {
        account: Some("other".to_owned()),
        ..pick()
    };
    let moved = Server {
        url: format!("{}/moved", s.url),
        ..s.clone()
    };
    for (after, holds) in [
        ((pick(), s.clone()), true),
        ((other, s.clone()), false),
        ((pick(), moved), false),
    ] {
        for method in ["tools/call", "tools/list"] {
            let t = signed_in("switched", &oauth(u64::MAX), ("acc-2", "acc-2"));
            let switched = Arc::new(AtomicBool::new(false));
            let now = Arc::clone(&switched);
            *t.service.hook.lock().unwrap() =
                Some(Box::new(move || now.store(true, Ordering::SeqCst)));
            let granted = || {
                let now = switched.load(Ordering::SeqCst);
                Ok(if now {
                    after.clone()
                } else {
                    (pick(), s.clone())
                })
            };
            let call = Call {
                thread: "t1",
                persona: &Agent::default(),
                pick: &pick(),
                server: &s,
                granted: &granted,
                check: &|_| Ok(()),
                raise: &|_, _, _| Err("no card".to_owned()),
            };
            let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": method,
                              "params": { "name": "a" } });
            let got = t.c.rpc(&call, &msg, &|| T0);
            let said = format!("{got:?}");
            assert_eq!(said.contains("changed during this call"), !holds, "{said}");
            assert_eq!(got == Ok(vec![ran()]), holds, "{said}");
            let tries = if holds { 2 } else { 1 };
            assert_eq!(sent(&t.web, "/mcp"), tries, "{method}: {after:?}");
        }
    }
}

#[test]
fn a_401_that_ends_the_sse_stream_opens_and_greets_a_new_one_with_the_new_token() {
    let t = signed_in("sse-ended", &oauth(u64::MAX), ("acc-1", "acc-2"));
    let s = server("sse", AuthKind::OAuth);
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" });
    assert_eq!(tell(&t.c, &s, &hello, &|| T0).unwrap(), [ran()]);
    t.web.seen.lock().unwrap().clear();
    *t.service.good.lock().unwrap() = "acc-2";
    for _ in 0..2 {
        assert_eq!(call(&t.c, &s), Ok(vec![ran()]), "{:?}", t.web.lines());
    }
    assert_eq!((sent(&t.web, "/token"), sent(&t.web, "/sse")), (1, 1));
    let seen = t.web.seen.lock().unwrap();
    let posts = seen.iter().filter(|s| s.url.ends_with("/messages"));
    let methods: Vec<String> = posts.map(method).collect();
    let run = "tools/call";
    let ready = "notifications/initialized";
    assert_eq!(methods, [run, "initialize", ready, run, run]);
}

#[test]
fn a_slow_401_does_not_take_a_replacement_token_that_expired_meanwhile() {
    let t = signed_in("slow", &oauth(u64::MAX), ("acc-3", "acc-2"));
    t.service.grants.lock().unwrap()["expires_in"] = json!(1);
    let clock = Arc::new(AtomicU64::new(T0));
    let (c, service, time) = (Arc::clone(&t.c), Arc::clone(&t.service), Arc::clone(&clock));
    *t.service.slow.lock().unwrap() = Some(Box::new(move || {
        let s = server("http", AuthKind::OAuth);
        let refused = refused();
        let read = || time.load(Ordering::SeqCst);
        let ((_, other), _) = c
            .credential(&s, ("main", ""), &read, Some(&refused))
            .unwrap();
        assert_eq!(other, "Bearer acc-2", "another call's replacement");
        time.store(T0 + 2_000, Ordering::SeqCst);
        service.grants.lock().unwrap()["access_token"] = json!("acc-3");
    }));
    let s = server("http", AuthKind::OAuth);
    let msg =
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "a" } });
    let got = tell(&t.c, &s, &msg, &|| clock.load(Ordering::SeqCst));
    assert_eq!(got, Ok(vec![ran()]));
    assert_eq!((sent(&t.web, "/mcp"), sent(&t.web, "/token")), (2, 2));
    let expires = format!("{}", T0 + 3_000);
    assert!(kept(&t.data).contains(&expires), "counted from the refresh");
}
