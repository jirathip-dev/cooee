//! Sign-ins and secrets: the accounts with their state, a login's calls, and the Face ID-guarded secrets.

use cooee_core::{
    api::{Empty, SecretCall, SecretList, SignIn},
    logins::View,
    pairing::Assertion,
};
use serde_json::json;

use crate::{served, support::Authenticator};

#[test]
fn the_signins_list_is_typed_and_an_unknown_provider_or_account_is_refused() {
    let (cooee, _shed) = served("api-signins", "");
    let all: Vec<SignIn> = cooee.typed("/signins");
    assert!(all.is_empty(), "no providers configured: {all:?}");
    let r = cooee.get("/signins/claude/default");
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(
        r.text().contains("no account claude/default"),
        "{}",
        r.text()
    );
    let _: Empty = cooee.post("/logins", &json!({}));
    let r = cooee.get("/logins/nobody");
    assert_eq!(r.status, 400, "{}", r.text());
    assert_eq!(r.header("cooee-error"), Some("1"));
    for (path, body) in [
        ("/logins/nobody", json!(null)),
        ("/logins/nobody/signout", json!({ "account": "default" })),
    ] {
        let r = cooee.send("POST", path, &[], &body);
        assert_eq!(r.status, 400, "{path}: {}", r.text());
    }
    let r = cooee.send(
        "POST",
        "/logins/nobody/send",
        &[],
        &json!({ "text": "123" }),
    );
    assert_eq!(r.status, 400, "no login is running: {}", r.text());
    let _: Empty = cooee.post("/logins/nobody/cancel", &json!({}));
    assert_eq!(cooee.stranger().get("/signins").status, 401);
}

#[test]
fn a_login_view_decodes_on_the_client() {
    let view: View = cooee_core::api::decode(
        br#"{"state":"none","screen":"","links":[],"why":null,"account":null}"#,
    )
    .unwrap();
    assert_eq!(view.state, "none");
}

#[test]
fn secrets_list_names_only_and_each_change_needs_face_id() {
    let (cooee, _shed) = served("api-secrets", "");
    let list: SecretList = cooee.typed("/secrets");
    assert!(list.secrets.is_empty(), "{list:?}");
    let bad = cooee.send(
        "POST",
        "/secrets/set",
        &[],
        &json!({ "key": "not a name", "value": "v" }),
    );
    assert_eq!(bad.status, 400, "{}", bad.text());
    assert!(bad.text().contains("Name it like a variable"));
    let lines = json!({ "key": "FLIGHTS_KEY", "value": "a\nb" });
    let r = cooee.send("POST", "/secrets/set", &[], &lines);
    assert_eq!(r.status, 400, "{}", r.text());
    let connector = json!({ "key": "connector.linear.main", "value": "v" });
    assert_eq!(
        cooee.send("POST", "/secrets/set", &[], &connector).status,
        400
    );
    for path in ["/secrets/set", "/secrets/view", "/secrets/remove"] {
        let r = cooee.send(
            "POST",
            path,
            &[],
            &json!({ "key": "FLIGHTS_KEY", "value": "v" }),
        );
        assert_eq!(r.status, 403, "{path}: {}", r.text());
        assert!(r.text().contains("Face ID"), "{path}: {}", r.text());
    }
    let key = Authenticator::new(&cooee);
    key.save(&cooee);
    let forged = Assertion {
        sig: "AAAA".to_owned(),
        ..key.get(&cooee)
    };
    let fake = SecretCall {
        key: "FLIGHTS_KEY".to_owned(),
        value: None,
        passkey: Some(forged),
    };
    let r = cooee.send("POST", "/secrets/view", &[], &fake);
    assert_eq!(r.status, 403, "a bad signature: {}", r.text());
    assert!(r.text().contains("signature"), "{}", r.text());
    assert_eq!(cooee.stranger().get("/secrets").status, 401);
}
