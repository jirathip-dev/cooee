use std::{fs, path::PathBuf, sync::Arc, time::Duration};

use serde_json::{Value, json};
use shed_client::{fake::Server, proto::Method};

use super::*;
use crate::{agents::Agent, provider::AccountSignIn};

fn scratch(name: &str) -> PathBuf {
    let d = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-logins-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&d).ok();
    fs::create_dir_all(&d).unwrap();
    d
}

fn logins(server: &Server, data: &std::path::Path) -> Arc<Logins> {
    let shed = Shed::new(server.socket().parent());
    Logins::new(shed, Providers::new(&crate::provider::defaults()), data)
}

fn acct(name: &str, state: &str, checked: bool) -> Value {
    let mut a = json!({"provider": "claude", "name": name, "line": ""});
    if checked {
        a["checked_at"] = json!(1);
        a["flow"] = json!({"state": state, "since": 1, "row": ""});
    }
    a
}

#[test]
fn an_older_cooees_account_folders_and_token_files_are_handed_to_shed_in_place() {
    let server = Server::start().unwrap();
    let data = scratch("adopt");
    let claude = data.join("accounts/claude");
    fs::create_dir_all(claude.join("work")).unwrap();
    fs::create_dir_all(claude.join(".hidden")).unwrap();
    fs::write(claude.join("side.token"), "t").unwrap();
    fs::write(claude.join("stray.txt"), "x").unwrap();
    let _logins = logins(&server, &data);
    let mut added = Vec::new();
    for _ in 0..200 {
        added = server
            .seen()
            .into_iter()
            .filter(|(m, _)| *m == Method::AccountAdd)
            .collect();
        if added.len() == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let names: Vec<&str> = added
        .iter()
        .filter_map(|(_, p)| p["name"].as_str())
        .collect();
    assert_eq!(names, ["side", "work"]);
    let side = &added.first().unwrap().1;
    assert_eq!(side["provider"], "claude");
    assert!(
        side["token_file"].as_str().unwrap().ends_with("side.token"),
        "{side}"
    );
    let work = &added.get(1).unwrap().1;
    assert!(work["folder"].as_str().unwrap().ends_with("work"), "{work}");
}

#[test]
fn a_sign_in_is_the_best_checked_account_and_a_signed_out_one_refuses_to_start() {
    let server = Server::start().unwrap();
    let all = json!([
        acct("a", "signed_out", true),
        acct("b", "signed_in", true),
        acct("c", "signed_in", false),
    ]);
    server.answer(Method::AccountLs, all);
    let l = logins(&server, &scratch("sign-in"));
    assert_eq!(l.sign_in("claude-acp", None), Some(AccountSignIn::Ready));
    assert_eq!(
        l.sign_in("claude-acp", Some("a")),
        Some(AccountSignIn::SignedOut)
    );
    assert_eq!(l.sign_in("claude-acp", Some("c")), None, "never checked");
    assert_eq!(l.sign_in("nobody-acp", None), None, "no provider");
    let e = l.ready("claude-acp", Some("a")).unwrap_err();
    assert_eq!(e.to_string(), "claude is signed out: sign in first");
    assert!(l.ready("claude-acp", Some("b")).is_ok());
}

#[test]
fn auto_runs_on_shed_s_pick_only_when_a_named_account_exists() {
    let server = Server::start().unwrap();
    server.answer(
        Method::AccountLs,
        json!([acct("default", "signed_in", true)]),
    );
    let l = logins(&server, &scratch("home"));
    let (account, launch) = l.home("claude-acp", None);
    assert_eq!((account.as_str(), launch.account), ("auto", None));
    let (account, launch) = l.home("claude-acp", Some("default"));
    assert_eq!((account.as_str(), launch.account), ("default", None));
    let (_, launch) = l.home("claude-acp", Some("work"));
    assert_eq!(launch.account.as_deref(), Some("work"));
    assert_eq!(l.home("nobody-acp", None).0, "");
    server.answer(
        Method::AccountLs,
        json!([
            acct("default", "signed_in", true),
            acct("work", "signed_in", true)
        ]),
    );
    assert_eq!(
        l.home("claude-acp", Some("")).1.account.as_deref(),
        Some("auto")
    );
}

#[test]
fn a_profile_s_settings_go_under_its_provider_s_key_and_one_without_a_key_is_refused() {
    let server = Server::start().unwrap();
    let data = scratch("settings");
    let file = data.join("guard.json");
    fs::write(&file, r#"{"hooks":{"PreToolUse":[]}}"#).unwrap();
    let l = logins(&server, &data);
    let a = Agent {
        id: "coder".into(),
        agent: "claude-acp".into(),
        account: Some("default".into()),
        settings: Some(file.clone()),
        env: [("A".to_owned(), "x".to_owned())].into(),
        policy: Some("ask".into()),
        ..Agent::default()
    };
    let meta = json!({"claudeCode": {"options": {"tools": []}}});
    let (account, launch) = l.agent(&a, (None, Some(meta)), &data).unwrap();
    assert_eq!(account, "default");
    let options = &launch.meta.unwrap()["claudeCode"]["options"];
    assert_eq!(options["tools"], json!([]));
    assert_eq!(options["settings"]["hooks"], json!({"PreToolUse": []}));
    assert_eq!(launch.env, [("A".to_owned(), "x".to_owned())]);
    assert_eq!(launch.policy.as_deref(), Some("ask"));
    let codex = Agent {
        agent: "codex-acp".into(),
        ..a.clone()
    };
    let e = l
        .agent(&codex, (None, None), &data)
        .unwrap_err()
        .to_string();
    assert!(e.contains("its ACP adapter takes no settings"), "{e}");
    fs::write(&file, "[]").unwrap();
    let e = l.agent(&a, (None, None), &data).unwrap_err().to_string();
    assert!(e.ends_with("guard.json: no settings object"), "{e}");
}

#[test]
fn efforts_and_the_cheapest_pick_come_from_shed_s_record_and_the_spec() {
    let server = Server::start().unwrap();
    let l = logins(&server, &scratch("efforts"));
    let efforts = l.efforts("claude-acp");
    let (model, effort) = l.cheapest("claude-acp");
    assert_eq!(model, "haiku");
    assert_eq!(effort, efforts.first().cloned().unwrap_or_default());
    assert_eq!(l.cheapest("nobody-acp"), (String::new(), String::new()));
    assert_eq!(l.effort("claude-acp", "").unwrap(), None);
    let e = l.effort("claude-acp", "ludicrous").unwrap_err().to_string();
    assert_eq!(e, "claude-acp offers no effort \"ludicrous\"");
    assert_eq!(l.provider_name("claude-acp"), "claude");
    assert_eq!(l.provider_name("nobody-acp"), "nobody");
    assert_eq!(l.provider_of("nobody-acp"), None);
    assert!(
        !l.gaps("nobody-acp").is_empty(),
        "a plain setup says every gap"
    );
}
