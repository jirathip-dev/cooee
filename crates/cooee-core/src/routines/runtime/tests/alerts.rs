use super::{
    MIN, MON,
    events::{approve, made, queued, secret, sign},
    runner,
};

#[test]
fn alerts_webhook_verifies_hmac_delivers_alerts_and_runs_bound_routines() {
    let (r, fake, data) = runner("alerts-in", true);
    let signal = br#"{"kind":"signal","host":"mini","check":"cooee/src/main.rs:9","status":"down","message":"panic at src/main.rs:9","at":"2026-12-20T00:00:00Z"}"#;
    assert_eq!(r.alerts_in(("", "sha256=00"), signal, MON).0, 503);

    secret(&data, crate::ops::ALERT_WEBHOOK_SECRET, "alert-key");
    assert_eq!(r.alerts_in(("", "sha256=00"), signal, MON).0, 401);
    assert_eq!(r.alerts_in(("", ""), signal, MON).0, 401);

    let bad_kind = br#"{"kind":"mystery","host":"mini"}"#;
    assert_eq!(
        r.alerts_in(("", &sign("alert-key", bad_kind)), bad_kind, MON)
            .0,
        400
    );

    let alive = br#"{"kind":"alive","host":"mini","check":null,"status":"up","message":"2 hosts, 0 down","at":"2026-12-20T00:00:00Z"}"#;
    assert_eq!(
        r.alerts_in(("", &sign("alert-key", alive)), alive, MON),
        (200, "alive".to_owned())
    );
    assert!(fake.with(|s| s.alerts.is_empty()));

    let sig = sign("alert-key", signal);
    assert_eq!(
        r.alerts_in(("", &sig), signal, MON),
        (202, "accepted".to_owned())
    );
    assert_eq!(fake.with(|s| s.alerts.len()), 1);
    assert!(fake.with(|s| s.alerts[0].title.contains("Alert signal")));
    assert_eq!(
        r.alerts_in(("", &sig), signal, MON + MIN),
        (200, "seen".to_owned())
    );

    let generic =
        br#"{"title":"High CPU","message":"web-1 at 98%","status":"firing","source":"grafana"}"#;
    assert_eq!(
        r.alerts_in(("", &sign("alert-key", generic)), generic, MON + 2 * MIN),
        (202, "accepted".to_owned())
    );
    assert_eq!(fake.with(|s| s.alerts.len()), 2);

    let a = serde_json::json!({
        "name": "Ops Alerts",
        "webhook": { "secret": "ALERT_WEBHOOK_SECRET", "silence": 15 },
        "prompt": "Triage alert"
    });
    let id = approve(&r, &fake, a);
    made(&r, MON);
    let check = br#"{"kind":"check","host":"mini","check":"disk","status":"down","message":"95% used","at":"2026-12-20T00:05:00Z"}"#;
    assert_eq!(
        r.alerts_in(("ev-2", &sign("alert-key", check)), check, MON + 5 * MIN),
        (202, "runs: 1".to_owned())
    );
    let ran = queued(&fake, 1);
    assert!(ran[0].starts_with("Triage alert\n\n"), "{ran:?}");
    assert!(
        r.heard(
            &r.list().unwrap().into_iter().find(|x| x.id == id).unwrap(),
            MON
        )
        .unwrap()
        .starts_with("last POST ")
    );
}

#[test]
fn unkeyed_alert_reruns_bound_routine_after_retry_window_while_keyed_stays_deduped() {
    let (r, fake, data) = runner("alerts-unkeyed", true);
    let a = serde_json::json!({ "name": "Ops", "webhook": { "secret": "ALERT_WEBHOOK_SECRET" }, "prompt": "Triage" });
    approve(&r, &fake, a);
    made(&r, MON);
    secret(&data, crate::ops::ALERT_WEBHOOK_SECRET, "k");

    let body = br#"{"kind":"check","host":"mini","check":"disk","status":"down","message":"95%"}"#;
    let sig = sign("k", body);
    assert_eq!(r.alerts_in(("", &sig), body, MON), (202, "runs: 1".into()));
    queued(&fake, 1);
    assert_eq!(
        r.alerts_in(("", &sig), body, MON + MIN),
        (200, "seen".into())
    );
    assert_eq!(
        r.alerts_in(("", &sig), body, MON + 30 * MIN),
        (202, "runs: 1".into())
    );
    assert_eq!(queued(&fake, 2).len(), 2);
    let keys: Vec<String> = fake.with(|s| s.queued.iter().map(|q| q.2.clone()).collect());
    assert_ne!(
        keys[0], keys[1],
        "repeat unkeyed alert must get its own run key"
    );

    assert_eq!(
        r.alerts_in(("ev-keyed", &sig), body, MON),
        (202, "runs: 1".into())
    );
    queued(&fake, 3);
    assert_eq!(
        r.alerts_in(("ev-keyed", &sig), body, MON + 30 * MIN),
        (200, "seen".into())
    );
}
