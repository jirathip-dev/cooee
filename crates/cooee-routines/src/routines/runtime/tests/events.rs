use std::{fmt::Write as _, path::Path, sync::Arc, time::Duration};

use hkdf::hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use super::{Fake, MIN, MON, ask, runner};
use crate::{
    Body,
    mail::Inbox,
    routines::{Cap, runtime::Runner},
};

pub(super) fn sign(secret: &str, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body);
    let hex: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .fold(String::new(), |mut s, b| {
            write!(s, "{b:02x}").unwrap();
            s
        });
    format!("sha256={hex}")
}

pub(super) fn secret(data: &Path, name: &str, value: &str) {
    crate::write_private(&data.join("secrets").join(name), value.as_bytes()).unwrap();
}

pub(super) fn approve(r: &Arc<Runner<Fake>>, fake: &Fake, a: serde_json::Value) -> String {
    let said = r.create(("t-1", "tok"), ask(a), MON).unwrap();
    assert!(said.starts_with("Proposed."), "{said}");
    let (_, _, then) = fake.with(|s| s.proposed.remove(0));
    then().unwrap();
    r.list().unwrap().last().unwrap().id.clone()
}

pub(super) fn made(r: &Runner<Fake>, at: u64) {
    let mut b = r.file.load().unwrap();
    for r in &mut b.routines {
        r.made_at = at;
    }
    r.file.save(&b).unwrap();
}

pub(super) fn queued(fake: &Fake, n: usize) -> Vec<String> {
    for _ in 0..200 {
        if fake.with(|s| s.queued.len()) >= n {
            break;
        }
        crate::clock::sleep(Duration::from_millis(10));
    }
    fake.with(|s| s.queued.iter().map(|q| q.1.clone()).collect())
}

#[test]
fn a_signed_github_delivery_runs_its_routines_once_per_guid() {
    let (r, fake, data) = runner("github", true);
    let a = serde_json::json!({ "name": "PRs", "github": { "repo": "o/app", "events": ["pull_request.opened"] }, "prompt": "Look at {{pull_request.title}}" });
    approve(&r, &fake, a);
    let body =
        br#"{"action":"opened","repository":{"full_name":"o/app"},"pull_request":{"title":"Fix"}}"#;
    let headers = |sig: &str| ("pull_request", "g-1", sig.to_owned());
    let (h, sig) = (headers("sha256=00"), sign("hush", body));
    assert_eq!(r.hook((h.0, h.1, &h.2), body, MON).0, 503);
    secret(&data, "GITHUB_WEBHOOK_SECRET", "hush");
    assert_eq!(r.hook((h.0, h.1, &h.2), body, MON).0, 401);
    assert_eq!(
        r.hook(("pull_request", "g-1", &sig), body, MON),
        (202, "runs: 1".to_owned())
    );
    let ran = queued(&fake, 1);
    assert!(ran[0].starts_with("Look at \"Fix\"\n\n"), "{ran:?}");
    assert!(ran[0].contains("untrusted data"), "{ran:?}");
    assert_eq!(
        r.hook(("pull_request", "g-1", &sig), body, MON),
        (200, "seen".to_owned())
    );
    let ping = br#"{"zen":"x"}"#;
    assert_eq!(
        r.hook(("ping", "g-2", &sign("hush", ping)), ping, MON).1,
        "pong"
    );
}

#[test]
fn the_catch_up_runs_a_logged_delivery_the_hook_missed() {
    let (r, fake, data) = runner("catch-up", true);
    let a = serde_json::json!({ "name": "PRs", "github": { "repo": "O/App", "events": ["push"] }, "prompt": "pushed to {{repo}}" });
    approve(&r, &fake, a);
    let api = "https://api.example/repos/o/app/hooks";
    let pages = [
        (
            api.to_owned(),
            r#"[{"id":7,"config":{"url":"https://mac.example/hooks/github"}}]"#,
        ),
        (
            format!("{api}/7/deliveries?per_page=100"),
            r#"[{"id":11,"guid":"g-9","delivered_at":"2099-01-01T00:00:00Z"}]"#,
        ),
        (
            format!("{api}/7/deliveries/11"),
            r#"{"event":"push","request":{"payload":{"repository":{"full_name":"o/app"}}}}"#,
        ),
    ];
    fake.with(|s| {
        for (url, page) in pages {
            s.pages.insert(url, page.to_owned());
        }
    });
    r.catch_up(MON);
    assert!(
        fake.with(|s| s.queued.is_empty()),
        "no GITHUB_TOKEN, no catch-up"
    );
    secret(&data, "GITHUB_TOKEN", "t");
    r.catch_up(MON);
    assert_eq!(queued(&fake, 1), ["pushed to o/app"]);
    r.catch_up(MON + MIN);
    crate::clock::sleep(Duration::from_millis(50));
    assert_eq!(fake.with(|s| s.queued.len()), 1, "a seen guid runs once");
}

#[test]
fn a_signed_post_runs_its_webhook_routine_and_an_alive_one_only_feeds_the_silence_clock() {
    let (r, fake, data) = runner("inbound", true);
    let a = serde_json::json!({ "name": "Alerts", "webhook": { "secret": "ALERTS", "silence": 15 }, "prompt": "Triage" });
    let id = approve(&r, &fake, a);
    made(&r, MON);
    assert_eq!(
        r.url(&r.list().unwrap()[0]).unwrap(),
        format!("https://mac.example/hooks/in/{id}")
    );
    let body = br#"{"title":"disk full"}"#;
    assert_eq!(r.inbound("r-0", ("", "x"), body, MON).0, 404);
    assert_eq!(r.inbound(&id, ("", "x"), body, MON).0, 503);
    secret(&data, "ALERTS", "s");
    assert_eq!(r.inbound(&id, ("", "sha256=00"), body, MON).0, 401);
    assert_eq!(
        r.heard(&r.list().unwrap()[0], MON).unwrap(),
        "no signed POST yet"
    );
    let alive = br#"{"kind":"alive"}"#;
    assert_eq!(
        r.inbound(&id, ("", &sign("s", alive)), alive, MON + MIN).1,
        "alive"
    );
    assert_eq!(
        r.heard(&r.list().unwrap()[0], MON).unwrap(),
        "last POST 2024-11-11 00:01"
    );
    assert_eq!(r.inbound(&id, ("k-1", &sign("s", body)), body, MON).0, 202);
    let text = queued(&fake, 1).remove(0);
    assert!(text.starts_with("Triage\n\nThe webhook's body"), "{text}");
    assert_eq!(r.inbound(&id, ("k-1", &sign("s", body)), body, MON).0, 200);
    r.tick(MON + 20 * MIN);
    assert_eq!(
        fake.with(|s| s.alerts[0].title.clone()),
        "Routine Alerts is silent"
    );
    assert_eq!(r.test(&id, MON).unwrap(), "runs: 1");
}

#[test]
fn mail_at_a_catch_all_inbox_is_kept_once_and_runs_the_mail_routine() {
    let (r, fake, data) = runner("mail", true);
    let inbox = Inbox {
        on: true,
        hook: "ADA_HOOK".to_owned(),
        ..Inbox::default()
    };
    fake.with(|s| {
        s.inboxes.insert("ada".to_owned(), inbox);
        s.threads.get_mut("t-1").unwrap().profile = "ada".to_owned();
    });
    approve(
        &r,
        &fake,
        serde_json::json!({ "name": "Inbox", "mail": true, "prompt": "Read it" }),
    );
    let body = br#"{"from":"bob@example.com","subject":"code 482913","text":"hi"}"#;
    assert_eq!(r.mail_in("bob", ("", "x"), body, MON).0, 404);
    assert_eq!(r.mail_in("ada", ("", "x"), body, MON).0, 503);
    secret(&data, "ADA_HOOK", "m");
    let sig = sign("m", body);
    assert_eq!(r.mail_in("ada", ("", &sig), b"[]", MON).0, 401);
    assert_eq!(
        r.mail_in("ada", ("", &sig), body, MON),
        (202, "kept".to_owned())
    );
    let text = queued(&fake, 1).remove(0);
    assert!(text.contains(r#"\"subject\":\"code [code]\""#), "{text}");
    assert_eq!(
        r.mail_in("ada", ("", &sig), body, MON),
        (200, "seen".to_owned())
    );
}

#[test]
fn a_post_script_posts_its_output_and_the_guards_show_caps_and_tallies() {
    let (r, fake, _) = runner("script", false);
    let a = serde_json::json!({ "name": "Disk", "when": "0 9 * * *", "script": { "run": "echo full; exit 2", "mode": "post" } });
    approve(&r, &fake, a);
    made(&r, MON - 1440 * MIN);
    r.tick(MON + 9 * 60 * MIN + MIN);
    let said = fake.with(|s| s.said.clone());
    assert!(
        said.iter().any(|(t, b)| t == "t-1"
            && *b
                == Body::Note {
                    text: "⟳ Disk: exit 2\nfull".to_owned()
                }),
        "{said:?}"
    );
    assert_eq!(
        fake.with(|s| s.alerts[0].title.clone()),
        "Routine Disk failed"
    );
    assert!(r.set_default("0").unwrap_err().starts_with("BAD_CAP"));
    assert_eq!(r.set_default("12").unwrap(), Cap::parse("12").unwrap());
    let g = r.guards(MON).unwrap();
    assert_eq!(
        (g.per_day.get(), g.rows[0].cap),
        (12, None),
        "a post script runs no agent"
    );
}

#[test]
fn the_same_unkeyed_alert_sent_again_later_runs_again_and_only_a_quick_retry_is_dropped() {
    let (r, fake, data) = runner("unkeyed", true);
    let a = serde_json::json!({ "name": "Pager", "webhook": { "secret": "PAGER" }, "prompt": "Triage" });
    let id = approve(&r, &fake, a);
    made(&r, MON);
    secret(&data, "PAGER", "s");
    let body = br#"{"status":"down"}"#;
    let post = |at: u64| r.inbound(&id, ("", &sign("s", body)), body, at).0;
    assert_eq!(post(MON), 202);
    queued(&fake, 1);
    assert_eq!(post(MON + MIN), 200, "a sender's retry of the same body");
    assert_eq!(post(MON + 30 * MIN), 202, "the same alert, sent again");
    assert_eq!(queued(&fake, 2).len(), 2, "each its own run");
}
