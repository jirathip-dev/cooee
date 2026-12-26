use std::{io::Write, os::unix::fs::PermissionsExt, path::Path, thread};

use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as B64},
};
use cooee_core::{Devices, write_private};
use p256::ecdsa::{Signature, SigningKey};

use super::*;
use crate::{
    Category,
    crypto::tests::{new_key, public},
    key::tests::{dir, mode},
    note::tests::test_note,
};

fn pem(body: &str) -> String {
    let p = "PRIVATE KEY-----";
    format!("-----BEGIN {p}\n{body}\n-----END {p}\n")
}

pub(crate) fn p8(k: &SecretKey) -> String {
    let head = "308187020100301306072a8648ce3d020106082a8648ce3d030107046d306b0201010420";
    let hex = |h: &str| {
        (0..h.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
            .collect::<Vec<u8>>()
    };
    let der: Vec<u8> = hex(head)
        .into_iter()
        .chain(k.to_bytes())
        .chain(hex("a144034200"))
        .chain(public(k))
        .collect();
    pem(&STANDARD.encode(der))
}

pub(crate) fn apns(url: &str) -> Apns {
    Apns {
        key_id: "KEY1234567".to_owned(),
        team_id: "TEAM123456".to_owned(),
        topic: "dev.cooee.app".to_owned(),
        env: ApnsEnv::Sandbox,
        url: Some(url.to_owned()),
    }
}

pub(crate) fn fake_apns(
    answer: fn(&str) -> (u16, &'static str),
) -> (String, std::sync::mpsc::Receiver<(String, String)>) {
    use std::io::{BufRead, BufReader, Read};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for c in l.incoming() {
            let mut c = c.unwrap();
            let mut r = BufReader::new(c.try_clone().unwrap());
            let (mut head, mut line) = (String::new(), String::new());
            while r.read_line(&mut line).unwrap() > 2 {
                head.push_str(&line.to_ascii_lowercase());
                line.clear();
            }
            let len = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length: "));
            let mut body = vec![0; len.map_or(0, |n| n.trim().parse().unwrap())];
            r.read_exact(&mut body).unwrap();
            let (code, why) = answer(&head);
            tx.send((head, String::from_utf8(body).unwrap())).unwrap();
            let out = format!(
                "HTTP/1.1 {code} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{why}",
                why.len()
            );
            c.write_all(out.as_bytes()).unwrap();
        }
    });
    (url, rx)
}

pub(crate) fn paired(dir: &Path, n: u64) -> Vec<String> {
    let devices = Devices::new(dir);
    (0..n)
        .map(|i| {
            let code = devices.pair(i).unwrap();
            let token = devices.claim(&code, "x", i).unwrap().unwrap();
            devices.find(&token, i).unwrap().unwrap().id
        })
        .collect()
}

#[test]
fn the_apns_jwt_has_the_key_id_and_team_and_lasts_under_an_hour() {
    use p256::ecdsa::{VerifyingKey, signature::Verifier};
    let k = new_key();
    let t = apns_jwt(&k, "KEY1234567", "TEAM123456", 1000);
    let (msg, sig) = t.rsplit_once('.').unwrap();
    let sig = Signature::from_slice(&B64.decode(sig).unwrap()).unwrap();
    VerifyingKey::from(&SigningKey::from(&k))
        .verify(msg.as_bytes(), &sig)
        .unwrap();
    let part = |i| -> serde_json::Value {
        serde_json::from_slice(&B64.decode(msg.split('.').nth(i).unwrap()).unwrap()).unwrap()
    };
    assert_eq!(
        part(0),
        serde_json::json!({"alg": "ES256", "kid": "KEY1234567"})
    );
    assert_eq!(
        part(1),
        serde_json::json!({"iss": "TEAM123456", "iat": 1000})
    );

    let push = Push::new(&dir("bearer"));
    let a = apns("http://x");
    let first = push.bearer(&a, &k, 1000);
    assert_eq!(push.bearer(&a, &k, 1000 + 49 * 60), first);
    let later = push.bearer(&a, &k, 1000 + 50 * 60);
    assert_ne!(later, first);
    let claims: serde_json::Value =
        serde_json::from_slice(&B64.decode(later.split('.').nth(1).unwrap()).unwrap()).unwrap();
    assert_eq!(claims["iat"], 4000);
}

fn assert_an_alert(head: &str, body: &str, bearer: &str) {
    assert!(head.starts_with("post "), "{head}");
    for h in [
        format!("authorization: bearer {}", bearer.to_ascii_lowercase()),
        "apns-topic: dev.cooee.app".to_owned(),
        "apns-push-type: alert".to_owned(),
        "apns-collapse-id: t1".to_owned(),
    ] {
        assert!(head.contains(&format!("{h}\r\n")), "{h} in {head}");
    }
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(
        body["aps"]["alert"],
        serde_json::json!({"title": "Fix the build", "body": "needs you"})
    );
    assert_eq!(
        (&body["aps"]["thread-id"], &body["url"]),
        (&"t1".into(), &"/t/t1".into())
    );
    assert!(body["aps"].get("category").is_none(), "{body}");
}

#[test]
fn a_push_goes_to_each_apns_token_and_a_410_drops_it() {
    let dir = dir("apns");
    let ids = paired(&dir, 3);
    let (url, got) = fake_apns(|head| match head.split_whitespace().nth(1).unwrap() {
        p if p.ends_with("bbbb") => (410, r#"{"reason":"Unregistered"}"#),
        p if p.ends_with("cccc") => (400, r#"{"reason":"BadDeviceToken"}"#),
        p if p.ends_with("dddd") => (500, r#"{"reason":"InternalServerError"}"#),
        _ => (200, ""),
    });
    let k = new_key();
    let pem = p8(&k);
    write_private(&dir.join("apns.p8"), pem.as_bytes()).unwrap();
    let push = Push::new(&dir).with_apns(Some(apns(&url)));
    assert_eq!(push.apns_ready(), Ok(()));
    let tok = |c: &str| c.repeat(32);
    for (id, c) in ids.iter().zip(["a", "b", "c"]) {
        push.register_apns(id, &tok(c).to_uppercase(), None)
            .unwrap();
    }
    push.register_apns(&ids[0], &tok("d"), Some(ApnsEnv::Production))
        .unwrap();
    push.register_apns("unpaired", &tok("e"), None).unwrap();
    assert!(push.register_apns(&ids[0], "not hex", None).is_err());

    let log = push.deliver(None, &test_note()).unwrap();
    let sent: Vec<(String, String)> = got.try_iter().collect();
    let paths: Vec<&str> = sent
        .iter()
        .map(|(h, _)| h.split_whitespace().nth(1).unwrap())
        .collect();
    assert_eq!(
        paths,
        ["a", "b", "c", "d"].map(|c| format!("/3/device/{}", tok(c)))
    );
    let bearer = push.bearer(&apns(&url), &k, now());
    for (head, body) in &sent {
        assert_an_alert(head, body, &bearer);
    }
    assert_eq!(push.endpoints(&ids[0]), [tok("a"), tok("d")]);
    assert!(push.endpoints(&ids[1]).is_empty() && push.endpoints(&ids[2]).is_empty());
    assert_eq!(push.endpoints("unpaired"), Vec::<String>::new());
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(log[0].contains("HTTP 500"), "{log:?}");
    let key_b64 = STANDARD.encode(k.to_bytes());
    assert!(!log[0].contains(pem.lines().nth(1).unwrap()) && !log[0].contains(&key_b64));
}

#[test]
fn each_push_kind_sets_its_category_and_interruption_level() {
    let push = Push::new(&dir("apns-kinds"));
    let (k, url) = (new_key(), "http://x".to_owned());
    let tok = |c: &str| c.repeat(32);
    let a = Sub {
        device: "dev".to_owned(),
        endpoint: tok("a"),
        apns: ApnsEnv::Production,
    };
    for (category, id) in [
        (Category::Approval, "approval"),
        (Category::Deny, "deny"),
        (Category::Reply, "reply"),
    ] {
        let n = Note {
            category,
            ..test_note()
        };
        let (_, _, body) = push.apns_post(&apns(&url), &k, &a, &n);
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            (&body["aps"]["category"], &body["aps"]["thread-id"]),
            (&id.into(), &"t1".into())
        );
    }
    for (level, word, sound) in [
        (Level::TimeSensitive, "time-sensitive", Some("default")),
        (Level::Active, "active", Some("default")),
        (Level::Passive, "passive", None),
    ] {
        let n = Note {
            level,
            ..test_note()
        };
        let (_, _, body) = push.apns_post(&apns(&url), &k, &a, &n);
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["aps"]["interruption-level"], word, "{body}");
        assert_eq!(body["aps"]["sound"].as_str(), sound, "{body}");
    }
}

#[test]
fn without_the_key_or_apns_table_nothing_goes_to_apns() {
    let dir = dir("apns-none");
    let ids = paired(&dir, 1);
    let (url, got) = fake_apns(|_| (200, ""));
    let (no_table, push) = (Push::new(&dir), Push::new(&dir).with_apns(Some(apns(&url))));
    push.register_apns(&ids[0], &"a".repeat(64), None).unwrap();
    assert_eq!(
        no_table.apns_ready(),
        Err("no [apns] in config.toml".to_owned())
    );
    assert_eq!(no_table.deliver(None, &test_note()).unwrap().len(), 1);
    let why = push.apns_ready().unwrap_err();
    assert!(
        why.starts_with("no ") && why.ends_with("apns.p8 (Apple Developer › Keys, APNs)"),
        "{why}"
    );
    assert_eq!(
        push.deliver(None, &test_note()).unwrap(),
        [format!(" to device {}: {why}", ids[0])]
    );

    let secret = pem("TOPSECRETNOTAKEY");
    let file = dir.join("apns.p8");
    std::fs::write(&file, secret).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let log = push.deliver(None, &test_note()).unwrap().concat();
    assert_eq!(mode(&file), 0o600);
    assert!(
        log.contains("is not an APNs key (.p8)") && !log.contains("TOPSECRET"),
        "{log}"
    );
    assert_eq!(got.try_iter().count(), 0);
    assert_eq!(push.endpoints(&ids[0]), ["a".repeat(64)]);
}

#[test]
fn an_old_browser_subscription_is_dropped_on_load_and_apns_tokens_still_get_pushes() {
    let dir = dir("apns-legacy");
    let ids = paired(&dir, 1);
    let (url, got) = fake_apns(|_| (200, ""));
    write_private(&dir.join("apns.p8"), p8(&new_key()).as_bytes()).unwrap();
    let old = serde_json::json!([
        {"device": ids[0], "endpoint": "https://push.example.com/x", "p256dh": "BCVx", "auth": "BTBZ"},
        {"device": ids[0], "endpoint": "https://push.example.com/y", "p256dh": "BCVx", "auth": "BTBZ", "reset": "the key changed"},
        {"device": ids[0], "endpoint": "a".repeat(64), "p256dh": "", "auth": "", "apns": "sandbox"},
    ]);
    std::fs::write(dir.join("push.json"), old.to_string()).unwrap();
    let push = Push::new(&dir).with_apns(Some(apns(&url)));
    assert_eq!(push.endpoints(&ids[0]), ["a".repeat(64)]);
    assert_eq!(
        push.deliver(None, &test_note()).unwrap(),
        Vec::<String>::new()
    );
    let paths: Vec<String> = got
        .try_iter()
        .map(|(h, _)| h.split_whitespace().nth(1).unwrap().to_owned())
        .collect();
    assert_eq!(paths, [format!("/3/device/{}", "a".repeat(64))]);
    push.register_apns(&ids[0], &"b".repeat(64), None).unwrap();
    let kept: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("push.json")).unwrap()).unwrap();
    assert_eq!(
        kept,
        serde_json::json!([
            {"device": ids[0], "endpoint": "a".repeat(64), "apns": "sandbox"},
            {"device": ids[0], "endpoint": "b".repeat(64), "apns": "sandbox"},
        ])
    );
}

#[test]
fn apns_post_bounds_collapse_id_and_payload_bytes() {
    let push = Push::new(&dir("apns-bounds"));
    let (k, url) = (new_key(), "http://x".to_owned());
    let sub = Sub {
        device: "dev".to_owned(),
        endpoint: "a".repeat(64),
        apns: ApnsEnv::Production,
    };
    let big = Note {
        title: "T".repeat(500),
        body: "B".repeat(5000),
        tag: format!("alert-{}", "s".repeat(80)),
        ..test_note()
    };
    let (_, headers, body) = push.apns_post(&apns(&url), &k, &sub, &big);
    let collapse = headers
        .iter()
        .find_map(|h| h.strip_prefix("apns-collapse-id: "))
        .unwrap();
    assert!(collapse.len() <= 64, "collapse={}", collapse.len());
    assert!(body.len() <= 4096, "payload={}", body.len());
    let parsed: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(parsed["aps"]["thread-id"], collapse);
}
