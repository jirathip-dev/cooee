use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use serde_json::json;

use super::{
    BASE, Setup, T0, call, oauth, pick, ran,
    replay::{HELLO, READY, RUN, ask, methods, msg},
    server, sign_in, signed_in, tell,
};
use crate::{
    connectors::tests::fake::json,
    mcp::{AuthKind, Pick, Server},
};

const NOTE: &str = "notifications/progress";

pub(super) fn greeted(kind: &str) -> (Setup, Server) {
    let t = signed_in(
        &format!("session-{kind}"),
        &oauth(u64::MAX),
        ("acc-1", "acc-2"),
    );
    let s = server(kind, AuthKind::OAuth);
    *t.service.session.lock().unwrap() = (kind == "http").then_some("s-1");
    assert_eq!(tell(&t.c, &s, &msg(HELLO), &|| T0).unwrap(), [ran()]);
    t.web.seen.lock().unwrap().clear();
    (t, s)
}

pub(super) fn lose_session(t: &Setup, kind: &str) {
    if kind == "http" {
        *t.service.session.lock().unwrap() = Some("s-2");
    } else {
        *t.service.good.lock().unwrap() = "acc-2";
    }
}

fn sign_in_again(t: &Setup, s: &Server) {
    sign_in(&t.c, s);
    *t.service.good.lock().unwrap() = "acc-2";
    t.web.seen.lock().unwrap().clear();
}

#[test]
fn a_session_is_not_used_for_another_endpoint_or_sign_in() {
    for (kind, path, posts) in [("http", "/mcp", "/mcp"), ("sse", "/sse", "/messages")] {
        for moves in [true, false] {
            let (t, mut s) = greeted(kind);
            if moves {
                s.url = format!("{BASE}/moved{path}");
            } else {
                sign_in_again(&t, &s);
            }
            if kind == "http" {
                *t.service.session.lock().unwrap() = Some("s-2");
            }
            for _ in 0..2 {
                assert_eq!(call(&t.c, &s).unwrap(), [ran()], "{kind}");
            }
            assert_eq!(methods(&t.web, posts), [HELLO, READY, RUN, RUN], "{kind}");
            let seen = t.web.seen.lock().unwrap();
            let there = seen.iter().filter(|r| r.url.ends_with(path));
            for r in there {
                assert_eq!(r.url, s.url, "nothing goes to the old endpoint");
                assert!(!r.headers.contains(&"Mcp-Session-Id: s-1".to_owned()));
            }
            t.live.reads(usize::from(kind == "sse"));
        }
    }
}

#[test]
fn a_call_is_not_sent_again_on_a_new_session_once_the_account_changed() {
    let (t, s) = greeted("http");
    lose_session(&t, "http");
    let switched = Arc::new(AtomicBool::new(false));
    let now = Arc::clone(&switched);
    *t.service.slow.lock().unwrap() = Some(Box::new(move || now.store(true, Ordering::SeqCst)));
    let granted = || {
        let other = switched.load(Ordering::SeqCst).then(|| "other".to_owned());
        let account = other.or_else(|| pick().account);
        Ok((Pick { account, ..pick() }, s.clone()))
    };
    let got = ask(&t.c, &s, &msg(RUN), (&granted, &|_| Ok(())), &|| T0).unwrap();
    let said = got[0]["error"]["message"].as_str().unwrap();
    assert!(said.contains("changed during this call"), "{said}");
    assert_eq!(methods(&t.web, "/mcp"), [RUN], "only the one answered 404");
}

#[test]
fn a_message_is_not_sent_on_a_session_whose_greeting_failed() {
    let no = json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32000, "message": "no" } });
    for (kind, path) in [("http", "/mcp"), ("sse", "/messages")] {
        for (step, answer, why) in [
            (HELLO, json(503, &json!({})), "HTTP 503"),
            (READY, json(503, &json!({})), "HTTP 503"),
            (HELLO, json(200, &no), "no"),
        ] {
            let (t, s) = greeted(kind);
            lose_session(&t, kind);
            *t.service.fails.lock().unwrap() = Some((step, answer));
            let e = call(&t.c, &s).unwrap_err();
            assert!(e.contains(why), "{kind} {step}: {e}");
            let sent = methods(&t.web, path);
            let runs = sent.iter().filter(|m| *m == RUN).count();
            assert_eq!((runs, sent.last().unwrap().as_str()), (1, step), "{kind}");
            t.live.reads(0);
            t.service.fails.lock().unwrap().take();
            t.web.seen.lock().unwrap().clear();
            assert_eq!(call(&t.c, &s).unwrap(), [ran()], "{kind} {step}");
            assert_eq!(methods(&t.web, path), [HELLO, READY, RUN], "{kind}");
        }
    }
}

#[test]
fn an_sse_stream_the_server_keeps_open_after_a_401_is_let_go() {
    let (t, s) = greeted("sse");
    t.live.keeps.store(true, Ordering::SeqCst);
    t.live.reads(1);
    lose_session(&t, "sse");
    assert_eq!(call(&t.c, &s).unwrap(), [ran()]);
    t.live.reads(1);
    *t.service.good.lock().unwrap() = "acc-3";
    call(&t.c, &s).unwrap_err();
    t.live.reads(0);
}

#[test]
fn a_call_under_way_still_gets_its_answer_on_a_stream_another_call_let_go() {
    let (t, s) = greeted("sse");
    t.live.keeps.store(true, Ordering::SeqCst);
    let (c, service, other) = (Arc::clone(&t.c), Arc::clone(&t.service), s.clone());
    *t.service.slow.lock().unwrap() = Some(Box::new(move || {
        *service.good.lock().unwrap() = "acc-2";
        let note = json!({ "jsonrpc": "2.0", "method": NOTE });
        assert_eq!(tell(&c, &other, &note, &|| T0), Ok(Vec::new()));
        *service.good.lock().unwrap() = "acc-1";
    }));
    assert_eq!(call(&t.c, &s).unwrap(), [ran()]);
    let sent = methods(&t.web, "/messages");
    assert_eq!(sent, [NOTE, HELLO, READY, NOTE, RUN]);
    t.live.reads(1);
}
