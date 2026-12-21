use super::*;

#[test]
fn hmac_verification_checks_valid_and_rejects_bad_signatures() {
    let secret = b"alert-secret";
    let body = br#"{"kind":"signal","host":"mini","check":"cooee/src/main.rs:10","status":"down","message":"panic at src/main.rs:10","at":"2026-12-20T00:00:00Z"}"#;
    let sig = sign(secret, body);
    let payload = AlertPayload::signed(&sig, body, secret).unwrap();
    assert!(matches!(
        payload,
        AlertPayload::Event(AlertEvent {
            kind: AlertKind::Signal,
            status: AlertStatus::Down,
            ..
        })
    ));

    for bad in [
        "",
        &sig[7..],
        &sig.replace("sha256=", "sha1="),
        "sha256=deadbeef",
        "sha256=abc",
        &format!("sha256={}", "0".repeat(64)),
    ] {
        let err = AlertPayload::signed(bad, body, secret).unwrap_err();
        assert_eq!(err.status(), 401, "{bad}");
    }
}

#[test]
fn parses_structured_events_batches_and_alive_heartbeats() {
    let cases = [
        (
            r#"{"kind":"signal","host":"mini","check":"svc/fp","status":"down","message":"boom","at":"2026-12-20T00:00:00Z"}"#,
            false,
            1,
        ),
        (
            r#"{"kind":"check","host":"mini","check":"disk","status":"down","message":"95%","at":"2026-12-20T00:00:00Z"}"#,
            false,
            1,
        ),
        (
            r#"{"kind":"host","host":"boat","check":null,"status":"up","message":"back","at":"2026-12-20T00:00:00Z"}"#,
            false,
            1,
        ),
        (
            r#"{"kind":"alive","host":"mini","check":null,"status":"up","message":"2 hosts, 0 down","at":"2026-12-20T00:00:00Z"}"#,
            true,
            1,
        ),
        (
            r#"{"kind":"batch","summary":"mini/disk down","changes":[{"kind":"check","host":"mini","check":"disk","status":"down","message":"95%","at":"2026-12-20T00:00:00Z"},{"kind":"signal","host":"mini","check":"cooee/fp","status":"down","message":"panic","at":"2026-12-20T00:00:00Z"}],"at":"2026-12-20T00:00:30Z"}"#,
            false,
            2,
        ),
    ];
    for (raw, alive, count) in cases {
        let p = AlertPayload::parse(raw.as_bytes()).unwrap();
        assert_eq!(p.is_alive(), alive, "{raw}");
        assert_eq!(p.events().len(), count, "{raw}");
        let (title, body) = p.alert_title_and_body();
        assert!(!title.is_empty() && !body.is_empty(), "{raw}");
        assert!(p.alert_tag().starts_with("alert"), "{}", p.alert_tag());
    }
    let bad = AlertPayload::parse(br#"{"kind":"unknown","host":"mini"}"#).unwrap_err();
    assert_eq!(bad.status(), 400);
}

#[test]
fn parses_generic_monitoring_alert_payloads_and_rejects_empty_objects() {
    let grafana = br#"{"title":"High latency","message":"p99 > 2s on web-1","status":"firing","source":"grafana"}"#;
    let parsed = AlertPayload::parse(grafana).unwrap();
    assert!(!parsed.is_alive());
    let (title, body) = parsed.alert_title_and_body();
    assert_eq!(title, "Alert (firing): High latency");
    assert_eq!(body, "p99 > 2s on web-1");
    assert_eq!(parsed.alert_tag(), "alert-grafana");

    let alertmanager = br#"{"status":"firing","receiver":"cooee","commonLabels":{"alertname":"DiskFull"},"commonAnnotations":{"summary":"95% used on /"},"alerts":[{"status":"firing"}]}"#;
    let am = AlertPayload::parse(alertmanager).unwrap();
    let (am_title, am_body) = am.alert_title_and_body();
    assert_eq!(am_title, "Alert (firing): DiskFull");
    assert_eq!(am_body, "95% used on /");
    assert_eq!(am.alert_tag(), "alert-cooee");

    let kuma = br#"{"monitor":{"name":"Homepage"},"msg":"HTTP 503"}"#;
    let ku = AlertPayload::parse(kuma).unwrap();
    let (ku_title, ku_body) = ku.alert_title_and_body();
    assert_eq!(ku_title, "Alert: Homepage");
    assert_eq!(ku_body, "HTTP 503");
    assert_eq!(ku.alert_tag(), "alert-Homepage");

    for bad in [b"{}".as_slice(), b"[]", b"not json", br#"{"foo":"bar"}"#] {
        let err = AlertPayload::parse(bad).unwrap_err();
        assert_eq!(err.status(), 400);
    }
}

#[test]
fn bounds_apns_tags_to_64_bytes_and_strips_controls() {
    let long_a = format!(r#"{{"source":"{}","message":"ok"}}"#, "a".repeat(60));
    let long_b = format!(r#"{{"source":"{}x","message":"ok"}}"#, "a".repeat(59));
    let (tag_a, tag_b) = (
        AlertPayload::parse(long_a.as_bytes()).unwrap().alert_tag(),
        AlertPayload::parse(long_b.as_bytes()).unwrap().alert_tag(),
    );
    assert!(tag_a.len() <= MAX_ALERT_TAG_BYTES, "len={}", tag_a.len());
    assert!(tag_b.len() <= MAX_ALERT_TAG_BYTES, "len={}", tag_b.len());
    assert_ne!(tag_a, tag_b, "distinct long tags should not collide");

    let utf8 = format!(r#"{{"source":"{}\r\n","message":"ok"}}"#, "🔥".repeat(20));
    let utf8_tag = AlertPayload::parse(utf8.as_bytes()).unwrap().alert_tag();
    assert!(utf8_tag.len() <= MAX_ALERT_TAG_BYTES);
    assert!(!utf8_tag.chars().any(char::is_control));
}

#[test]
fn bounds_apns_title_body_and_large_batches_below_4kib() {
    let huge = format!(
        r#"{{"source":"svc","title":"{}","message":"{}"}}"#,
        "t".repeat(500),
        "b".repeat(4100),
    );
    let (title, body) = AlertPayload::parse(huge.as_bytes())
        .unwrap()
        .alert_title_and_body();
    assert!(
        title.len() <= MAX_ALERT_TITLE_BYTES,
        "title={}",
        title.len()
    );
    assert!(body.len() <= MAX_ALERT_BODY_BYTES, "body={}", body.len());
    assert!(title.ends_with('…') && body.ends_with('…'));

    let ctrl = serde_json::json!({ "source": "svc", "message": "\x01".repeat(800) }).to_string();
    let (_, esc_body) = AlertPayload::parse(ctrl.as_bytes())
        .unwrap()
        .alert_title_and_body();
    assert!(serde_json::to_string(&esc_body).unwrap().len() <= MAX_ALERT_BODY_BYTES + 2);

    let changes: Vec<serde_json::Value> = (0..120)
        .map(|i| {
            serde_json::json!({
                "kind": "check",
                "host": format!("host-{i}-{}", "h".repeat(40)),
                "check": format!("check-{i}-{}", "c".repeat(40)),
                "status": "down",
                "message": format!("failure details {}", "d".repeat(80)),
                "at": "2026-12-20T00:00:00Z"
            })
        })
        .collect();
    let batch = serde_json::json!({
        "kind": "batch",
        "summary": "s".repeat(400),
        "changes": changes,
        "at": "2026-12-20T00:00:30Z"
    });
    let p_batch = AlertPayload::parse(batch.to_string().as_bytes()).unwrap();
    let (b_title, b_body) = p_batch.alert_title_and_body();
    assert!(b_title.len() <= MAX_ALERT_TITLE_BYTES);
    assert!(b_body.len() <= MAX_ALERT_BODY_BYTES);
    let apns = serde_json::json!({
        "aps": {
            "alert": {"title": b_title, "body": b_body},
            "thread-id": p_batch.alert_tag(),
            "interruption-level": "passive"
        },
        "url": "/",
        "item": 0
    });
    assert!(
        apns.to_string().len() <= 4096,
        "apns={}",
        apns.to_string().len()
    );
}
