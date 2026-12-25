use std::{
    fs,
    path::{Path, PathBuf},
};

use cooee_core::{
    agents::Agent,
    api::{Empty, SignIn},
    logins::{SignInStep, View},
    provider::AccountSignIn,
    shed_proto::{Method, RunParams},
};
use serde_json::{Value, json};

use crate::{
    api::threads::eventually,
    served,
    support::{Cooee, FakeShed, scratch, version},
};

const PROVIDERS: &str = "[[providers]]\nname = \"fake\"\nagent = \"fake-acp\"\n";

const LINK: &str = "https://login.example.com/authorize?state=s1-link";

const CODE: &str = "KMRT-28VX";

const QUESTION: &str = "Paste code here if prompted > ";

const TERMINAL: &str = "login-fake-work";

fn account(name: &str, state: &str) -> Value {
    json!({ "provider": "fake", "name": name, "line": "", "checked_at": 1,
            "flow": { "state": state, "since": 1, "row": "" },
            "usage": { "windows": [{ "id": "7d", "used_pct": 15, "resets_at": null }], "read_at": 1 } })
}

struct Setup {
    dir: PathBuf,
    shed: FakeShed,
    cooee: Cooee,
}

fn setup(name: &str, answer: &'static str) -> Setup {
    let dir = scratch(name);
    let shed = FakeShed::start(&dir.join("shed"), version());
    let remote = json!({ "link": "https://login.example.com/", "answer": answer });
    let record = json!({ "id": "fake-acp", "agent": "fake", "login": "fake in", "status": "fake st",
                         "logout": "fake out", "remote_login": remote });
    let agents = json!([{ "id": "fake-acp", "provider": record,
                          "installed": { "id": "fake-acp", "version": "1", "distribution": "npx", "cmd": ["fake-acp"] } }]);
    fs::write(shed.dir.join("agents.json"), agents.to_string()).unwrap();
    shed.put_account(account("default", "signed_in"));
    shed.put_account(account("work", "signed_out"));
    shed.handle(Method::AccountLogin, move |w, p| {
        let remote = p.get("remote") == Some(&json!(true));
        assert!(remote, "no browser opens on the Mini");
        w.run(RunParams {
            name: Some(TERMINAL.to_owned()),
            cwd: "/".into(),
            ..RunParams::default()
        })?;
        w.write(TERMINAL, QUESTION);
        let code = (answer == "none").then_some(CODE);
        Ok(json!({ "terminal": TERMINAL, "link": LINK, "code": code, "answer": answer }))
    });
    let known = shed.clone();
    shed.handle(Method::AccountAnswer, move |w, p| {
        let text = p.get("answer").and_then(Value::as_str).unwrap_or_default();
        w.write(TERMINAL, &format!("{text}\n"));
        if !text.contains('#') {
            let told = "That doesn't look like the full code.";
            w.write(TERMINAL, &format!("{told}\n{QUESTION}"));
            return Ok(json!({}));
        }
        let good = text == "good-code#s1";
        if good {
            known.put_account(account("work", "signed_in"));
        }
        w.exit(TERMINAL, i32::from(!good))?;
        Ok(json!({}))
    });
    let cooee = Cooee::spawned(&dir, &shed.dir, PROVIDERS);
    Setup { dir, shed, cooee }
}

impl Setup {
    fn until(&self, step: SignInStep) -> View {
        let mut v = View::default();
        eventually(|| {
            v = self.cooee.typed("/logins/fake");
            v.step == step
        });
        v
    }

    fn row(&self, name: &str) -> SignIn {
        self.cooee.typed(&format!("/signins/fake/{name}"))
    }

    fn written(self) -> String {
        drop(self.cooee);
        let mut out = String::new();
        read_all(&self.dir.join("cooee.err"), &mut out);
        read_all(&self.dir.join("data"), &mut out);
        read_all(&self.dir.join("state"), &mut out);
        out
    }
}

fn read_all(at: &Path, out: &mut String) {
    if at.is_dir() {
        for e in fs::read_dir(at).unwrap().flatten() {
            read_all(&e.path(), out);
        }
    } else if let Ok(bytes) = fs::read(at) {
        out.push_str(&String::from_utf8_lossy(&bytes));
    }
}

#[test]
fn an_account_signs_in_with_a_pasted_code_and_no_code_or_link_is_written_down() {
    let s = setup("api-signin-paste", "paste");
    let _: Agent = (s.cooee).post(
        "/personas",
        &json!({ "name": "Ada", "agent": "fake-acp", "account": "work" }),
    );
    let _: Agent = (s.cooee).post("/personas", &json!({ "name": "Bo", "agent": "fake-acp" }));
    let row = s.row("work");
    assert_eq!(
        (row.state, row.can_sign_out),
        (AccountSignIn::SignedOut, true)
    );
    assert_eq!(row.bots, ["Ada"], "Bo picks the account that works");
    assert!(s.row("default").bots.contains(&"Bo".to_owned()));

    let work = json!({ "account": "work" });
    let _: Empty = s.cooee.post("/logins/fake", &work);
    let v = s.until(SignInStep::PasteCode);
    assert_eq!((v.link.as_deref(), v.code), (Some(LINK), None));
    let other = s.cooee.send("POST", "/logins/fake", &[], &json!({}));
    assert_eq!(other.status, 400, "{}", other.text());
    assert!(other.text().contains("Cancel it first"), "{}", other.text());
    let blank = json!({ "text": "  " });
    let blank = s.cooee.send("POST", "/logins/fake/send", &[], &blank);
    assert!(blank.text().contains("Paste the code first."));

    let _: Empty = s
        .cooee
        .post("/logins/fake/send", &json!({ "text": " bad-code#s1 " }));
    let v = s.until(SignInStep::Failed);
    let why = v.why.expect("a reason");
    assert!(why.contains("didn’t accept that"), "{why}");

    let _: Empty = s.cooee.post("/logins/fake", &work);
    s.until(SignInStep::PasteCode);
    let _: Empty = s
        .cooee
        .post("/logins/fake/send", &json!({ "text": "good-code#s1" }));
    s.until(SignInStep::Done);
    assert_eq!(s.row("work").state, AccountSignIn::Ready);

    let written = s.written();
    for secret in ["bad-code", "good-code", "s1-link"] {
        assert!(!written.contains(secret), "{secret} was written");
    }
}

#[test]
fn a_login_that_asks_again_asks_the_owner_again_and_says_why() {
    let s = setup("api-signin-again", "paste");
    let _: Empty = s.cooee.post("/logins/fake", &json!({ "account": "work" }));
    assert_eq!(s.until(SignInStep::PasteCode).why, None);
    for wrong in ["half-code", "https://copied.example/page", "half-code"] {
        let _: Empty = (s.cooee).post("/logins/fake/send", &json!({ "text": wrong }));
        let v = s.until(SignInStep::PasteCode);
        assert_eq!(v.link.as_deref(), Some(LINK));
        let why = v.why.expect("a reason");
        assert!(why.contains("Copy the whole code"), "{why}");
    }
    assert!(s.shed.with(|w| w.terminal(TERMINAL).unwrap().live()));
    let _: Empty = (s.cooee).post("/logins/fake/send", &json!({ "text": "good-code#s1" }));
    s.until(SignInStep::Done);
    let written = s.written();
    for secret in ["half-code", "copied.example", "good-code"] {
        assert!(!written.contains(secret), "{secret} was written");
    }
}

#[test]
fn a_code_to_type_in_is_shown_and_a_cancelled_sign_in_is_gone() {
    let s = setup("api-signin-code", "none");
    let _: Empty = s.cooee.post("/logins/fake", &json!({ "account": "work" }));
    let v = s.until(SignInStep::EnterCode);
    assert_eq!(
        (v.link.as_deref(), v.code.as_deref()),
        (Some(LINK), Some(CODE))
    );
    let _: Empty = s.cooee.post("/logins/fake/cancel", &json!({}));
    assert_eq!(s.cooee.typed::<View>("/logins/fake"), View::default());
    assert!(s.shed.with(|w| w.terminal(TERMINAL).is_err()), "still runs");
    assert!(!s.written().contains(CODE));
}

#[test]
fn signing_out_keeps_the_account_in_the_list_to_sign_in_again() {
    let s = setup("api-signout", "paste");
    let removed = s.shed.clone();
    s.shed.handle(Method::AccountRm, move |_, p| {
        assert_eq!(p["name"], "work");
        removed.put_account(json!({ "provider": "fake", "name": "work" }));
        Ok(json!({}))
    });
    s.shed.handle(Method::AccountAdd, |_, p| {
        Ok(account(p["name"].as_str().unwrap(), "signed_out"))
    });
    let out = |name: &str| {
        let account = json!({ "account": name });
        s.cooee.send("POST", "/logins/fake/signout", &[], &account)
    };
    assert_eq!(out("work").status, 200);
    let added = s
        .shed
        .seen()
        .into_iter()
        .filter(|(m, _)| *m == Method::AccountAdd);
    assert!(added.map(|(_, p)| p["name"].clone()).any(|n| n == "work"));
    assert_eq!(s.row("work").state, AccountSignIn::SignedOut);

    let known = s.shed.clone();
    s.shed.handle(Method::Exec, move |_, p| {
        assert_eq!(p["cmd"], json!(["env", "sh", "-c", "fake out"]));
        known.put_account(account("default", "signed_out"));
        Ok(json!({ "code": 0, "stdout": [], "stderr": [] }))
    });
    let r = out("default");
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(s.row("default").state, AccountSignIn::SignedOut);
}

#[test]
fn an_unknown_provider_or_account_is_refused_and_a_stranger_sees_nothing() {
    let (cooee, _shed) = served("api-signins", "");
    let all: Vec<SignIn> = cooee.typed("/signins");
    assert!(all.is_empty(), "no providers configured: {all:?}");
    let r = cooee.get("/signins/claude/default");
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(r.text().contains("no account claude/default"));
    let _: Empty = cooee.post("/logins", &json!({}));
    let r = cooee.get("/logins/nobody");
    assert_eq!((r.status, r.header("cooee-error")), (400, Some("1")));
    for (path, body) in [
        ("/logins/nobody", json!(null)),
        ("/logins/nobody/signout", json!({ "account": "default" })),
        ("/logins/nobody/send", json!({ "text": "123" })),
    ] {
        let r = cooee.send("POST", path, &[], &body);
        assert_eq!(r.status, 400, "{path}: {}", r.text());
    }
    let _: Empty = cooee.post("/logins/nobody/cancel", &json!({}));
    assert_eq!(cooee.stranger().get("/signins").status, 401);
}
