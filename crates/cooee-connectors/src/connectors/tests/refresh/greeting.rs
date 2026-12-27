use serde_json::{Value, json};

use super::{
    T0, call, oauth, ran,
    replay::{HELLO, READY, RUN, ask, methods, msg},
    server,
    session::{greeted, lose_session},
    signed_in, tell,
};
use crate::{
    connectors::{IDLE, tests::fake::json},
    mcp::AuthKind,
};

const PATHS: [(&str, &str); 2] = [("http", "/mcp"), ("sse", "/messages")];

fn step(method: &str) -> Value {
    if method == READY {
        json!({ "jsonrpc": "2.0", "method": READY })
    } else {
        msg(method)
    }
}

fn unrelated() -> Value {
    json!({ "jsonrpc": "2.0", "id": 999, "result": {} })
}

#[test]
fn a_call_after_the_clients_own_greeting_was_rejected_greets_first() {
    let no = json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32000, "message": "no" } });
    for (kind, path) in PATHS {
        for (rejected, answer) in [
            (HELLO, json(503, &json!({}))),
            (HELLO, json(200, &no)),
            (READY, json(503, &json!({}))),
        ] {
            let t = signed_in("rejected", &oauth(u64::MAX), ("acc-1", "acc-2"));
            let s = server(kind, AuthKind::OAuth);
            if rejected == READY {
                tell(&t.c, &s, &msg(HELLO), &|| T0).unwrap();
            }
            *t.service.fails.lock().unwrap() = Some((rejected, answer));
            tell(&t.c, &s, &step(rejected), &|| T0).unwrap();
            t.live.reads(0);
            t.service.fails.lock().unwrap().take();
            t.web.seen.lock().unwrap().clear();
            for _ in 0..2 {
                assert_eq!(call(&t.c, &s).unwrap(), [ran()], "{kind} {rejected}");
            }
            assert_eq!(methods(&t.web, path), [HELLO, READY, RUN, RUN], "{kind}");
        }
    }
}

#[test]
fn a_call_after_the_clients_own_greeting_was_never_sent_greets_first() {
    for (kind, path) in PATHS {
        let (t, s) = greeted(kind);
        let ended = || Err("ended".to_owned());
        let e = ask(&t.c, &s, &step(READY), (&ended, &|_| Ok(())), &|| T0).unwrap_err();
        assert_eq!(e, "ended");
        assert_eq!(call(&t.c, &s).unwrap(), [ran()], "{kind}");
        assert_eq!(methods(&t.web, path), [HELLO, READY, RUN], "{kind}");
    }
}

#[test]
fn a_greeting_is_taken_only_by_the_answer_to_its_own_id() {
    for own in [true, false] {
        let (t, s) = greeted("http");
        lose_session(&t, "http");
        *t.service.fails.lock().unwrap() = Some((HELLO, json(200, &unrelated())));
        if own {
            tell(&t.c, &s, &msg(HELLO), &|| T0).unwrap();
            t.web.seen.lock().unwrap().clear();
        }
        let e = call(&t.c, &s).unwrap_err();
        assert!(e.contains("didn't answer the session's initialize"), "{e}");
        let want = if own { vec![HELLO] } else { vec![RUN, HELLO] };
        assert_eq!(methods(&t.web, "/mcp"), want, "the call waits");
    }
}

#[test]
fn a_404_from_a_server_that_gave_no_session_is_the_answer() {
    let t = signed_in("stateless", &oauth(u64::MAX), ("acc-1", "acc-2"));
    let s = server("http", AuthKind::OAuth);
    tell(&t.c, &s, &msg(HELLO), &|| T0).unwrap();
    t.web.seen.lock().unwrap().clear();
    *t.service.fails.lock().unwrap() = Some((RUN, json(404, &json!({}))));
    for calls in 1..=2 {
        let got = call(&t.c, &s).unwrap();
        assert_eq!(got[0]["error"]["message"], "the server answered HTTP 404");
        assert_eq!(methods(&t.web, "/mcp"), vec![RUN; calls], "sent once each");
    }
}

#[test]
fn a_session_let_go_after_half_an_hour_is_greeted_again() {
    for (kind, path) in PATHS {
        let (t, s) = greeted(kind);
        for _ in 0..2 {
            let got = tell(&t.c, &s, &msg(RUN), &|| T0 + IDLE);
            assert_eq!(got, Ok(vec![ran()]), "{kind}");
        }
        assert_eq!(methods(&t.web, path), [HELLO, READY, RUN, RUN], "{kind}");
        t.live.reads(usize::from(kind == "sse"));
    }
}
