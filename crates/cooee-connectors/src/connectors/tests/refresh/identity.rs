use std::{
    fs, io,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    BASE, ITEM, Setup, T0, call, item, kept, oauth, pick, ran, replay::RUN, sent, server, sign_in,
    signed_in, switch_user,
};
use crate::{
    agents::Agent,
    connectors::{Allowed, Call, Permit, tests::fake::FILES},
    mcp::{AuthKind, Server},
};

const BEFORE: u64 = 1_700_000_000_000;

static SAVED: Mutex<Option<mpsc::Sender<()>>> = Mutex::new(None);

#[test]
fn a_write_allowed_on_a_card_does_not_run_as_who_signed_in_meanwhile() {
    let t = signed_in("card-switch", &oauth(u64::MAX), ("acc-2", "acc-2"));
    let s = server("http", AuthKind::OAuth);
    let raise = |_: &str, _: (String, String), allow: Allowed| {
        switch_user(&t.c, &s);
        allow().map(drop)
    };
    let write = Call {
        thread: "t1",
        persona: &Agent::default(),
        pick: &pick(),
        server: &s,
        granted: &|| Ok((pick(), s.clone())),
        check: &|_| Ok(()),
        raise: &raise,
    };
    let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": RUN, "params": { "name": "write" } });
    let got = t.c.rpc(&write, &msg, &|| BEFORE).unwrap();
    let said = got[0]["error"]["message"].as_str().unwrap();
    assert!(said.contains("changed during this call"), "{said}");
    assert_eq!(sent(&t.web, "/mcp"), 0, "{:?}", t.web.lines());
}

#[test]
fn a_late_allow_runs_only_on_the_server_account_and_sign_in_its_card_named() {
    let t = signed_in("late-allow", &oauth(u64::MAX), ("acc-1", "acc-2"));
    let asked = Permit {
        thread: "t1".to_owned(),
        server: server("http", AuthKind::OAuth),
        account: Some("main".to_owned()),
        sign_in: Some("one".to_owned()),
        tool: "write".to_owned(),
        args: "{}".to_owned(),
    };
    let cards: Mutex<Vec<Allowed>> = Mutex::default();
    let raise = |_: &str, _: (String, String), allow: Allowed| {
        cards.lock().unwrap().push(allow);
        Ok(())
    };
    let ask = |key: &Permit| {
        let who = (&Agent::default(), &pick());
        t.c.ask_within(&raise, who, key, (BEFORE, 1))
    };
    ask(&asked).unwrap_err();
    let allow = cards.lock().unwrap().pop().unwrap();
    allow().unwrap();
    let moved = Server {
        url: format!("{BASE}/moved/mcp"),
        ..asked.server.clone()
    };
    for other in [
        Permit {
            sign_in: Some("two".to_owned()),
            ..asked.clone()
        },
        Permit {
            account: Some("other".to_owned()),
            ..asked.clone()
        },
        Permit {
            server: moved,
            ..asked.clone()
        },
    ] {
        ask(&other).unwrap_err();
        assert!(cards.lock().unwrap().pop().is_some(), "{other:?} asks");
    }
    assert_eq!(ask(&asked), Ok(()));
    assert!(cards.lock().unwrap().is_empty(), "no second card");
}

#[test]
fn a_token_left_with_no_account_is_not_sent() {
    let pasted = json!({ "kind": "token", "value": "acc-1" });
    for (auth, token) in [
        (AuthKind::OAuth, oauth(u64::MAX)),
        (AuthKind::OAuth, oauth(T0)),
        (AuthKind::Token, pasted),
    ] {
        let t = signed_in("no-row", &token, ("acc-1", "acc-2"));
        fs::remove_file(t.data.join("connectors.json")).unwrap();
        let e = call(&t.c, &server("http", auth)).unwrap_err();
        assert_eq!(e, "acme (main) needs sign-in");
        assert!(t.web.lines().is_empty(), "{:?}", t.web.lines());
    }
}

fn write_allowed_after(t: &Setup, s: &Server, act: &dyn Fn()) -> Result<Vec<Value>, String> {
    let raise = |_: &str, _: (String, String), allow: Allowed| {
        act();
        allow().map(drop)
    };
    let write = Call {
        thread: "t1",
        persona: &Agent::default(),
        pick: &pick(),
        server: s,
        granted: &|| Ok((pick(), s.clone())),
        check: &|_| Ok(()),
        raise: &raise,
    };
    let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": RUN, "params": { "name": "write" } });
    t.c.rpc(&write, &msg, &|| BEFORE)
}

fn paste(t: &Setup, value: &str) -> Result<String, String> {
    let s = server("http", AuthKind::Token);
    let flow = t.c.signin(&s, "main", (BASE, "127.0.0.1:9"), T0)?.flow;
    t.c.paste("acme", &flow, value, T0)
}

fn sign_in_again(t: &Setup, s: &Server) {
    if s.auth == Some(AuthKind::OAuth) {
        sign_in(&t.c, s);
    } else {
        paste(t, "acc-2").unwrap();
    }
}

#[test]
fn a_write_allowed_while_a_new_sign_in_is_saved_waits_and_is_not_sent_as_it() {
    let pasted = json!({ "kind": "token", "value": "acc-1" });
    for (auth, credential) in [
        (AuthKind::OAuth, oauth(u64::MAX)),
        (AuthKind::Token, pasted),
    ] {
        let mut t = signed_in("mid-save", &credential, ("acc-2", "acc-2"));
        let (tx, saved) = mpsc::channel();
        *SAVED.lock().unwrap() = Some(tx);
        Arc::get_mut(&mut t.c).unwrap().vault.set = |data, name, value| {
            (FILES.set)(data, name, value)?;
            let tx = SAVED.lock().unwrap();
            tx.as_ref().unwrap().send(()).map_err(io::Error::other)
        };
        let s = server("http", auth);
        let (done, got) = mpsc::channel();
        thread::scope(|on| {
            let file = t.c.file.lock().unwrap();
            let (t, s) = (&t, &s);
            on.spawn(move || {
                let act = || {
                    on.spawn(|| sign_in_again(t, s));
                    saved.recv().unwrap();
                    assert!(kept(&t.data).contains("acc-2"));
                };
                done.send(write_allowed_after(t, s, &act)).unwrap();
            });
            let early = got.recv_timeout(Duration::from_millis(200));
            drop(file);
            assert!(early.is_err(), "it waits for the save: {early:?}");
        });
        let got = got.recv().unwrap().unwrap();
        let said = got[0]["error"]["message"].as_str().unwrap();
        assert!(said.contains("changed during this call"), "{said}");
        assert_eq!(sent(&t.web, "/mcp"), 0, "{:?}", t.web.lines());
        assert_eq!(call(&t.c, &s), Ok(vec![ran()]), "a new call uses it");
    }
}

#[test]
fn a_sign_in_whose_account_is_not_saved_leaves_the_token_before_it() {
    let t = signed_in("unsaved", &oauth(u64::MAX), ("acc-1", "acc-2"));
    let (at, before) = (t.data.join("connectors.json"), kept(&t.data));
    let accounts = fs::read_to_string(&at).unwrap();
    let s = server("http", AuthKind::OAuth);
    fs::write(&at, "broken").unwrap();
    paste(&t, "acc-2").unwrap_err();
    assert_eq!(kept(&t.data), before);
    fs::write(&at, &accounts).unwrap();
    assert_eq!(
        call(&t.c, &s),
        Ok(vec![ran()]),
        "the old sign-in still runs"
    );
    t.c.signout("acme", "main").unwrap();
    fs::write(&at, "broken").unwrap();
    paste(&t, "acc-2").unwrap_err();
    assert!(!item(&t.data, ITEM).exists(), "no token without an account");
}

#[test]
fn a_token_of_another_sign_in_than_its_accounts_is_never_sent() {
    for (kind, expires) in [("oauth", u64::MAX), ("oauth", T0), ("token", 0)] {
        let other = json!({ "kind": kind, "sign_in": "other", "value": "acc-2",
                            "access": "acc-2", "refresh": "ref-2", "expires": expires });
        let t = signed_in("other", &other, ("acc-2", "acc-2"));
        let auth = if kind == "oauth" {
            AuthKind::OAuth
        } else {
            AuthKind::Token
        };
        let e = call(&t.c, &server("http", auth)).unwrap_err();
        assert_eq!(e, "acme (main) needs sign-in");
        let said = t.c.signout("acme", "main").unwrap();
        assert!(said.contains("wasn't told"), "{said}");
        assert!(t.web.lines().is_empty(), "{:?}", t.web.lines());
    }
}
