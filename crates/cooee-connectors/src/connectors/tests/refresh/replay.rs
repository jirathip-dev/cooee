use std::{
    cell::Cell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use serde_json::{Value, json};

use super::{
    Setup, T0, call, kept, method, oauth, pick, ran, sent, server, signed_in, switch_user, tell,
};
use crate::{
    agents::Agent,
    connectors::{
        Call, Clock, Connectors,
        tests::fake::{FILES, Live, Web, json},
    },
    mcp::{AuthKind, Pick, Server},
};

pub(super) const HELLO: &str = "initialize";
pub(super) const READY: &str = "notifications/initialized";
pub(super) const RUN: &str = "tools/call";

pub(super) fn msg(method: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": { "name": "a" } })
}

fn ready() -> Value {
    json!({ "jsonrpc": "2.0", "method": READY })
}

pub(super) fn methods(web: &Web, path: &str) -> Vec<String> {
    let seen = web.seen.lock().unwrap();
    let there = seen.iter().filter(|s| s.url.ends_with(path));
    there.map(method).collect()
}

pub(super) type Granted<'a> = &'a dyn Fn() -> Result<(Pick, Server), String>;
pub(super) type Check<'a> = &'a dyn Fn(&str) -> Result<(), String>;

pub(super) fn ask(
    c: &Connectors,
    s: &Server,
    m: &Value,
    (granted, check): (Granted<'_>, Check<'_>),
    now: Clock<'_>,
) -> Result<Vec<Value>, String> {
    let call = Call {
        thread: "t1",
        persona: &Agent::default(),
        pick: &pick(),
        server: s,
        granted,
        check,
        raise: &|_, _, allow| allow().map(drop),
    };
    c.rpc(&call, m, now)
}

fn greeted(name: &str, s: &Server) -> Setup {
    let t = signed_in(name, &oauth(u64::MAX), ("acc-1", "acc-2"));
    assert_eq!(tell(&t.c, s, &msg(HELLO), &|| T0).unwrap(), [ran()]);
    t.web.seen.lock().unwrap().clear();
    t
}

#[test]
fn a_call_is_not_sent_again_under_another_sign_in_of_the_same_account_name() {
    let t = signed_in("same-name", &oauth(u64::MAX), ("acc-2", "acc-2"));
    let s = server("http", AuthKind::OAuth);
    let (c, other) = (Arc::clone(&t.c), s.clone());
    *t.service.slow.lock().unwrap() = Some(Box::new(move || {
        switch_user(&c, &other);
    }));
    let write = json!({ "jsonrpc": "2.0", "id": 1, "method": RUN, "params": { "name": "write" } });
    let granted = || Ok((pick(), s.clone()));
    let e = ask(&t.c, &s, &write, (&granted, &|_| Ok(())), &|| {
        1_700_000_000_000
    })
    .unwrap_err();
    assert!(e.contains("changed during this call"), "{e}");
    assert_eq!(sent(&t.web, "/mcp"), 1, "{:?}", t.web.lines());
    assert!(kept(&t.data).contains("acc-2"), "the new sign-in is kept");
    assert_eq!(call(&t.c, &s).unwrap(), [ran()], "a new call uses it");
}

#[test]
fn a_sign_out_while_the_grant_is_read_stops_the_call_on_each_try() {
    for tries in [0, 1] {
        let t = signed_in("late-signout", &oauth(u64::MAX), ("acc-2", "acc-2"));
        let s = server("http", AuthKind::OAuth);
        let granted = || {
            if sent(&t.web, "/mcp") == tries {
                t.c.signout("acme", "main")?;
            }
            Ok((pick(), s.clone()))
        };
        let got = ask(&t.c, &s, &msg(RUN), (&granted, &|_| Ok(())), &|| T0).unwrap();
        let said = got[0]["error"]["message"].as_str().unwrap();
        assert!(said.contains("changed during this call"), "{said}");
        assert_eq!(sent(&t.web, "/mcp"), tries);
    }
}

#[test]
fn a_call_revoked_while_its_session_is_made_again_is_not_sent() {
    for (kind, path) in [("sse", "/messages"), ("http", "/mcp")] {
        let s = server(kind, AuthKind::OAuth);
        let t = signed_in(kind, &oauth(u64::MAX), ("acc-1", "acc-2"));
        *t.service.session.lock().unwrap() = (kind == "http").then_some("s-1");
        let (service, revoked) = (Arc::clone(&t.service), Arc::new(AtomicBool::new(false)));
        let flag = Arc::clone(&revoked);
        let armed = Arc::new(AtomicBool::new(false));
        let arm = Arc::clone(&armed);
        let web = Arc::new(Web::new(move |seen| {
            if method(seen) == HELLO && arm.load(Ordering::SeqCst) {
                flag.store(true, Ordering::SeqCst);
            }
            service.answer(seen)
        }));
        let c = Connectors::new(&t.data, FILES, Arc::new(Live::new(&web)));
        assert_eq!(tell(&c, &s, &msg(HELLO), &|| T0).unwrap(), [ran()]);
        armed.store(true, Ordering::SeqCst);
        if kind == "http" {
            *t.service.session.lock().unwrap() = Some("s-2");
        } else {
            *t.service.good.lock().unwrap() = "acc-2";
        }
        let check = |_: &str| {
            let held = !revoked.load(Ordering::SeqCst);
            held.then_some(()).ok_or_else(|| "revoked".to_owned())
        };
        let granted = || Ok((pick(), s.clone()));
        let got = ask(&c, &s, &msg(RUN), (&granted, &check), &|| T0).unwrap();
        assert_eq!(got[0]["error"]["message"], "revoked", "{kind}: {got:?}");
        let runs = methods(&web, path).iter().filter(|m| *m == RUN).count();
        assert_eq!(runs, 1, "{kind}: only the refused one");
        assert_eq!(call(&c, &s).unwrap(), [ran()], "{kind}: the next one runs");
        assert_eq!(methods(&web, path).last().unwrap(), RUN);
    }
}

#[test]
fn a_token_that_expires_before_it_is_sent_is_not_sent_on_either_try() {
    let s = server("http", AuthKind::OAuth);
    for (tries, expires) in [(0, T0), (1, u64::MAX)] {
        let t = signed_in("expired", &oauth(expires), ("acc-2", "acc-2"));
        t.service.grants.lock().unwrap()["expires_in"] = json!(1);
        let clock = Cell::new(T0);
        let check = |_: &str| {
            if sent(&t.web, "/token") == 1 {
                clock.set(T0 + 2_000);
            }
            Ok(())
        };
        let granted = || Ok((pick(), s.clone()));
        let got = ask(&t.c, &s, &msg(RUN), (&granted, &check), &|| clock.get()).unwrap();
        let said = got[0]["error"]["message"].as_str().unwrap();
        assert!(said.contains("expired before this call was sent"), "{said}");
        assert_eq!((sent(&t.web, "/mcp"), sent(&t.web, "/token")), (tries, 1));
    }
}

#[test]
fn an_sse_stream_that_fails_to_open_again_is_greeted_once_it_does() {
    let s = server("sse", AuthKind::OAuth);
    let t = greeted("reopen", &s);
    *t.service.good.lock().unwrap() = "acc-3";
    let e = call(&t.c, &s).unwrap_err();
    assert!(e.contains("401"), "{e}");
    *t.service.good.lock().unwrap() = "acc-2";
    t.web.seen.lock().unwrap().clear();
    for _ in 0..2 {
        assert_eq!(call(&t.c, &s).unwrap(), [ran()]);
    }
    assert_eq!(methods(&t.web, "/messages"), [HELLO, READY, RUN, RUN]);
}

#[test]
fn a_clients_own_greeting_is_sent_once_when_its_session_is_made_again() {
    for (m, retried) in [(ready(), vec![HELLO, READY]), (msg(HELLO), vec![HELLO])] {
        let first = m["method"].as_str().unwrap();
        let want = [vec![first], retried].concat();
        let s = server("sse", AuthKind::OAuth);
        let t = greeted("own-sse", &s);
        *t.service.good.lock().unwrap() = "acc-2";
        tell(&t.c, &s, &m, &|| T0).unwrap();
        assert_eq!(methods(&t.web, "/messages"), want, "sse");
        let s = server("http", AuthKind::OAuth);
        let t = signed_in("own-http", &oauth(u64::MAX), ("acc-1", "acc-2"));
        *t.service.session.lock().unwrap() = Some("s-1");
        tell(&t.c, &s, &msg(HELLO), &|| T0).unwrap();
        t.web.seen.lock().unwrap().clear();
        *t.service.session.lock().unwrap() = Some("s-2");
        tell(&t.c, &s, &m, &|| T0).unwrap();
        assert_eq!(methods(&t.web, "/mcp"), want, "http");
    }
}

#[test]
fn a_list_sent_again_shows_only_the_tools_of_the_grant_now() {
    let t = signed_in("narrowed", &oauth(u64::MAX), ("acc-2", "acc-2"));
    let s = server("http", AuthKind::OAuth);
    let service = Arc::clone(&t.service);
    let tools = json!({ "id": 1, "result": { "tools": [{ "name": "a" }, { "name": "b" }] } });
    let web = Arc::new(Web::new(move |seen| {
        if method(seen) == "tools/list" && service.lets_in(seen) {
            return json(200, &tools);
        }
        service.answer(seen)
    }));
    let c = Connectors::new(&t.data, FILES, web);
    let granted = || {
        let tools = Some(vec!["a".to_owned()]);
        Ok((Pick { tools, ..pick() }, s.clone()))
    };
    let got = ask(&c, &s, &msg("tools/list"), (&granted, &|_| Ok(())), &|| T0).unwrap();
    assert_eq!(got[0]["result"]["tools"], json!([{ "name": "a" }]));
}
