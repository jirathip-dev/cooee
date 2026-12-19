//! Pairing: a typed code, a new device's request approved or declined, and the passkeys.

use cooee_core::{
    Asking,
    api::{Challenge, ClaimState, PairAsked, PairOutcome, PasskeyRow, Said},
    pairing::Code,
};
use serde_json::json;

use crate::served;

#[test]
fn a_wrong_code_says_how_many_tries_are_left_and_a_fresh_one_pairs() {
    let (cooee, _shed) = served("api-pair-code", "");
    let other = cooee.stranger();
    let fresh: Code = cooee.post("/devices/pair", &json!({}));
    assert_eq!(fresh.code.len(), 6, "{fresh:?}");
    assert!(
        fresh.svg.starts_with("<?xml") || fresh.svg.contains("<svg"),
        "a QR code"
    );
    let wrong = if fresh.code == "000000" {
        "111111"
    } else {
        "000000"
    };
    let r = other.send("POST", "/pair", &[], &json!({ "code": wrong }));
    assert_eq!(r.status, 403);
    assert_eq!(r.typed::<PairOutcome>(), PairOutcome::Wrong { left: 4 });
    let r = other.send("POST", "/pair", &[], &json!({ "code": fresh.code }));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.typed::<PairOutcome>(), PairOutcome::Paired);
    assert!(r.header("set-cookie").unwrap().starts_with("cooee="));
    assert!(
        !r.text().contains("token"),
        "the token is only in the cookie"
    );
    let r = other.send("POST", "/pair", &[], &json!({ "code": fresh.code }));
    assert_eq!(r.typed::<PairOutcome>(), PairOutcome::Expired);
}

#[test]
fn a_new_devices_request_waits_until_a_paired_one_declines_it() {
    let (cooee, _shed) = served("api-pair-ask", "");
    let other = cooee.stranger();
    let asked: PairAsked = other.post("/pair/request", &json!({}));
    assert!(!asked.word.is_empty() && !asked.claim.is_empty());
    let r = other.send("POST", "/pair/claim", &[], &json!({ "claim": asked.claim }));
    assert_eq!(
        (r.status, r.typed::<ClaimState>()),
        (202, ClaimState::Waiting)
    );
    let asks: Vec<Asking> = cooee.typed("/pair/asks");
    assert_eq!(asks.len(), 1);
    assert_eq!(asks[0].word, asked.word);
    let r = cooee.send(
        "POST",
        "/pair/answer",
        &[],
        &json!({ "id": asks[0].id, "yes": true }),
    );
    assert_eq!(r.status, 400, "approving needs a passkey: {}", r.text());
    let said: Said = cooee.post("/pair/answer", &json!({ "id": asks[0].id, "yes": false }));
    assert_eq!(said.text, "declined");
    let r = other.send("POST", "/pair/claim", &[], &json!({ "claim": asked.claim }));
    assert_eq!(r.status, 403);
    assert!(matches!(
        r.typed::<ClaimState>(),
        ClaimState::Declined { .. }
    ));
}

#[test]
fn a_challenge_is_open_and_the_passkeys_start_empty() {
    let (cooee, _shed) = served("api-passkeys", "");
    let c: Challenge = cooee.stranger().post("/passkey/challenge", &json!({}));
    assert!(!c.challenge.is_empty() && c.ids.is_empty());
    let keys: Vec<PasskeyRow> = cooee.typed("/passkeys");
    assert_eq!(keys, []);
    let r = cooee.send("POST", "/passkeys/remove", &[], &json!({ "id": "nope" }));
    assert_eq!(r.status, 404);
}

#[test]
fn a_flood_of_requests_to_pair_is_refused_and_keeps_the_first() {
    let (cooee, _shed) = served("api-pair-flood", "");
    let other = cooee.stranger();
    let from = |n: usize| format!("100.64.0.{n}");
    let ask = |n: usize| {
        let who = from(n);
        other.send(
            "POST",
            "/pair/request",
            &[("X-Forwarded-For", &who)],
            &json!({}),
        )
    };
    let first: PairAsked = ask(1).typed();
    assert_eq!(ask(1).status, 200, "an address may ask twice");
    for _ in 0..20 {
        let r = ask(1);
        assert_eq!(
            r.status,
            429,
            "one address can't take every place: {}",
            r.text()
        );
        assert!(r.text().contains("This device asked to pair too often"));
    }
    // Other addresses fill the rest, then are refused while those wait.
    assert_eq!((ask(2).status, ask(3).status), (200, 200));
    for n in 4..20 {
        let r = ask(n);
        assert_eq!(r.status, 429, "{}", r.text());
    }
    let asks: Vec<Asking> = cooee.typed("/pair/asks");
    assert_eq!(asks.len(), 4);
    let r = other.send("POST", "/pair/claim", &[], &json!({ "claim": first.claim }));
    assert_eq!(
        r.status,
        202,
        "the first request is still there: {}",
        r.text()
    );
    // Declining one frees its place, and a refused address wasn't charged for it.
    let id = asks.last().unwrap().id.clone();
    let r = cooee.send(
        "POST",
        "/pair/answer",
        &[],
        &json!({ "id": id, "yes": false }),
    );
    assert!(r.status < 300, "{}", r.text());
    assert_eq!(ask(4).status, 200);
}

#[test]
fn a_paired_devices_challenge_outlives_a_flood_of_open_ones() {
    let (cooee, _shed) = served("api-passkey-flood", "");
    let mine: Challenge = cooee.post("/passkey/challenge", &json!({}));
    let stranger = cooee.stranger();
    for _ in 0..40 {
        let _: Challenge = stranger.post("/passkey/challenge", &json!({}));
    }
    // Spending it: a ceremony past the challenge check fails later, on its site, not "ran out".
    let client = json!({ "type": "webauthn.get", "challenge": mine.challenge, "origin": "https://evil.example" });
    let client = base64::Engine::encode(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD,
        client.to_string(),
    );
    let r = cooee.send(
        "POST",
        "/pair/answer",
        &[],
        &json!({ "id": "nope0000", "yes": true, "passkey": { "id": "x", "client": client, "auth": "", "sig": "" } }),
    );
    assert_eq!(r.status, 403);
    assert!(r.text().contains("another site"), "{}", r.text());
}
