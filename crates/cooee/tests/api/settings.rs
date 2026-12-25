use cooee_core::{
    api::{SecretCall, SecretList},
    pairing::Assertion,
};
use serde_json::json;

use crate::{served, support::Authenticator};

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
