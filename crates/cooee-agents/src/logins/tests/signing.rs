use std::sync::{Mutex, mpsc};

use cooee_proto::logins::SignInStep;
use shed_client::proto::{ErrorCode, RpcError, RunParams};

use super::*;

const TERMINAL: &str = "login-claude-work";

fn until(l: &Logins, name: &str, step: SignInStep) -> View {
    let (_tx, rx) = mpsc::channel::<()>();
    for _ in 0..2000 {
        let v = l.view(name).unwrap();
        if v.step == step {
            return v;
        }
        rx.recv_timeout(Duration::from_millis(5)).ok();
    }
    panic!("never {step:?}: {:?}", l.view(name));
}

fn signing(server: &Server, login: Value) {
    server.handle(Method::AccountLogin, move |w, _| {
        w.run(RunParams {
            name: Some(TERMINAL.to_owned()),
            cwd: "/".into(),
            ..RunParams::default()
        })?;
        Ok(login.clone())
    });
}

#[test]
fn a_page_cooee_cant_read_says_what_to_do_and_a_callback_takes_only_a_local_address() {
    let server = Server::start().unwrap();
    server.answer(Method::AccountStatus, acct("work", "signed_out", true));
    signing(&server, json!({ "terminal": TERMINAL, "answer": "paste" }));
    let l = logins(&server, &scratch("unclear"));
    l.start("claude", Some("work"), false).unwrap();
    assert_eq!(until(&l, "claude", SignInStep::Unclear).link, None);
    let e = l.send("claude", "abc").unwrap_err().to_string();
    assert_eq!(e, "No sign-in is waiting for a code.");
    server.with(|w| w.exit(TERMINAL, 1)).unwrap();
    let why = until(&l, "claude", SignInStep::Failed).why.unwrap();
    assert!(why.contains("on the Mini itself"), "{why}");

    server.with(|w| w.exit(TERMINAL, 1)).ok();
    let link = "https://accounts.google.com/o";
    signing(
        &server,
        json!({ "terminal": TERMINAL, "link": link, "answer": "callback" }),
    );
    server.fail(
        Method::AccountAnswer,
        RpcError::new(ErrorCode::InvalidParams, "the login took no callback"),
    );
    l.start("claude", Some("work"), false).unwrap();
    until(&l, "claude", SignInStep::PasteAddress);
    let e = l.send("claude", "https://evil.example/").unwrap_err();
    assert!(e.to_string().contains("http://localhost"), "{e}");
    let e = l
        .send("claude", "http://localhost:1/cb?code=1")
        .unwrap_err();
    assert!(e.to_string().contains("took no callback"), "{e}");
    let v = l.view("claude").unwrap();
    assert_eq!(
        (v.step, v.link.as_deref()),
        (SignInStep::PasteAddress, Some(link))
    );
}

#[test]
fn a_login_that_says_nothing_to_an_answer_is_asked_for_another_and_can_still_finish() {
    let server = Server::start().unwrap();
    server.answer(Method::AccountStatus, acct("work", "signed_in", true));
    server.answer(Method::AccountAnswer, json!({}));
    let l = logins(&server, &scratch("silent"));
    let link = "https://accounts.google.com/o";
    let cases = [
        ("paste", "abc", SignInStep::PasteCode, "code"),
        (
            "callback",
            "http://localhost:1/other",
            SignInStep::PasteAddress,
            "address",
        ),
    ];
    for (answer, text, step, what) in cases {
        signing(
            &server,
            json!({ "terminal": TERMINAL, "link": link, "answer": answer }),
        );
        l.start("claude", Some("work"), false).unwrap();
        assert_eq!(until(&l, "claude", step).why, None);
        l.hand("claude", text, Duration::ZERO).unwrap();
        let v = until(&l, "claude", step);
        assert_eq!(v.link.as_deref(), Some(link));
        let why = v.why.unwrap();
        assert!(why.contains(&format!("If the {what} was wrong")), "{why}");
        l.hand("claude", text, Duration::from_secs(60)).unwrap();
        assert_eq!(l.view("claude").unwrap().step, SignInStep::Checking);
        server.with(|w| w.exit(TERMINAL, 0)).unwrap();
        until(&l, "claude", SignInStep::Done);
        server.with(|w| w.terminals.remove(TERMINAL));
    }
}

#[test]
fn a_sign_in_cancelled_while_it_starts_leaves_no_terminal_or_new_account() {
    let server = Server::start().unwrap();
    let (tx, removed) = mpsc::channel();
    let gone = Mutex::new(tx);
    server.handle(Method::AccountRm, move |_, p| {
        gone.lock().unwrap().send(p["name"].clone()).unwrap();
        Ok(json!({}))
    });
    server.answer(Method::AccountLs, json!([]));
    server.answer(Method::AccountAdd, acct("account-2", "signed_out", false));
    server.answer(Method::AccountStatus, acct("account-2", "signed_out", true));
    signing(&server, json!({ "terminal": TERMINAL, "answer": "paste" }));
    server.hold(Method::AccountLogin, None);
    let l = logins(&server, &scratch("cancel"));
    l.start("claude", None, true).unwrap();
    assert_eq!(l.view("claude").unwrap().step, SignInStep::Starting);
    l.cancel("claude").unwrap();
    assert_eq!(l.view("claude").unwrap(), View::default());
    server.release(Method::AccountLogin, None);
    let name = removed.recv_timeout(Duration::from_secs(10));
    assert_eq!(name, Ok(json!("account-2")));
    assert!(server.with(|w| w.terminal(TERMINAL).is_err()));
    assert_eq!(l.view("claude").unwrap(), View::default());
}

#[test]
fn a_login_shed_refuses_or_a_provider_without_a_page_says_so() {
    let server = Server::start().unwrap();
    server.fail(
        Method::AccountLogin,
        RpcError::new(ErrorCode::InvalidParams, "no such account"),
    );
    let l = logins(&server, &scratch("refused"));
    l.start("claude", Some("gone"), false).unwrap();
    let why = until(&l, "claude", SignInStep::Failed).why.unwrap();
    assert!(why.contains("no such account"), "{why}");
    let specs = [Spec {
        name: "gemini".into(),
        agent: "gemini".into(),
        ..Spec::default()
    }];
    let shed = Shed::new(server.socket().parent());
    let l = Logins::new(shed, Providers::new(&specs), &scratch("no-page"));
    let e = l.start("gemini", None, false).unwrap_err().to_string();
    assert!(e.contains("Sign in on the Mini itself"), "{e}");
    let e = l.sign_out("gemini", "default").unwrap_err().to_string();
    assert_eq!(e, "Sign out of Gemini on the Mini itself.");
}

fn drifted(state: &str, folder: &std::path::Path) -> Value {
    let mut a = acct("work", state, true);
    a["drift"] = json!("drifted");
    a["folder"] = json!(folder);
    a
}

fn signed_in_beside_an_old_file(name: &str, state: &str, writes: bool) -> View {
    let server = Server::start().unwrap();
    let data = scratch(name);
    let file = data.join(".credentials.json");
    fs::write(&file, "old").unwrap();
    let old = std::time::UNIX_EPOCH + Duration::from_secs(1);
    let open = fs::File::options().write(true).open(&file).unwrap();
    open.set_modified(old).unwrap();
    server.answer(Method::AccountLs, json!([drifted(state, &data)]));
    server.answer(Method::AccountStatus, drifted(state, &data));
    signing(
        &server,
        json!({ "terminal": TERMINAL, "link": "https://claude.ai/x", "answer": "paste" }),
    );
    let l = logins(&server, &data);
    l.start("claude", Some("work"), false).unwrap();
    until(&l, "claude", SignInStep::PasteCode);
    if writes {
        fs::write(&file, "new").unwrap();
    }
    server.with(|w| w.exit(TERMINAL, 0)).unwrap();
    let step = if writes || state == "signed_out" {
        SignInStep::Failed
    } else {
        SignInStep::Done
    };
    until(&l, "claude", step)
}

#[test]
fn an_old_file_beside_a_sign_in_that_works_is_no_failure() {
    let v = signed_in_beside_an_old_file("old-file", "signed_in", false);
    assert_eq!(v, SignInStep::Done.into_view());
}

#[test]
fn a_sign_in_that_wrote_only_the_file_says_where_to_go() {
    for state in ["signed_in", "signed_out"] {
        let v = signed_in_beside_an_old_file("kept", state, true);
        let why = v.why.unwrap();
        assert!(why.contains("kept the old sign-in"), "{state}: {why}");
    }
}

#[test]
fn a_sign_in_that_wrote_nothing_is_one_that_didnt_finish() {
    let v = signed_in_beside_an_old_file("nothing", "signed_out", false);
    assert_eq!(
        v.why.as_deref(),
        Some("The sign-in didn’t finish. Try again.")
    );
}

#[test]
fn the_default_account_s_file_is_in_the_home_folder_and_a_named_one_s_in_its_own() {
    let server = Server::start().unwrap();
    let folder = scratch("folders");
    server.answer(
        Method::AccountLs,
        json!([
            acct("default", "signed_in", true),
            drifted("signed_in", &folder)
        ]),
    );
    let l = logins(&server, &folder);
    let path = |name: &str| l.login_file("claude", name).map(|f| f.path);
    let home = PathBuf::from(crate::env_var("HOME").unwrap());
    assert_eq!(
        path("default"),
        Some(home.join(".claude/.credentials.json"))
    );
    assert_eq!(path("work"), Some(folder.join(".credentials.json")));
    assert_eq!(path("gone"), None);
    assert!(
        l.login_file("codex", "default").is_none(),
        "it keeps one copy"
    );
}

#[test]
fn an_account_at_its_limit_is_a_better_pick_than_one_that_needs_a_sign_in() {
    let server = Server::start().unwrap();
    let folder = scratch("better");
    let limited = acct("default", "at_limit", true);
    server.answer(
        Method::AccountLs,
        json!([limited, drifted("signed_out", &folder)]),
    );
    let l = logins(&server, &folder);
    assert_eq!(l.sign_in("claude-acp", None), Some(AccountSignIn::Limited));
    assert_eq!(
        l.sign_in("claude-acp", Some("work")),
        Some(AccountSignIn::Drifted)
    );
}

#[test]
fn accounts_are_found_under_the_name_shed_keeps_them_by() {
    let server = Server::start().unwrap();
    let mut google = acct("work", "signed_in", true);
    google["provider"] = json!("antigravity-acp");
    server.answer(Method::AccountLs, json!([google]));
    let l = logins(&server, &scratch("google"));
    let sheets = l.sheets();
    let all: Vec<_> = sheets.iter().flat_map(|s| &s.accounts).collect();
    assert_eq!(all.len(), 1);
    assert_eq!(
        l.sign_in("antigravity-acp", None),
        Some(AccountSignIn::Ready)
    );
    let asked = server.seen().pop().unwrap().1;
    assert_eq!(asked["provider"], "antigravity-acp");
    assert!(l.view("antigravity-acp").is_ok() && l.view("antigravity").is_ok());
    let bot = |name: &str, account: Option<&str>| Agent {
        name: name.into(),
        agent: "antigravity-acp".into(),
        account: account.map(Into::into),
        ..Agent::default()
    };
    let bots = [
        bot("Auto", None),
        bot("Named", Some("work")),
        bot("Other", Some("home")),
    ];
    assert_eq!(l.bots(all[0], &[all[0].clone()], &bots), ["Auto", "Named"]);
}
