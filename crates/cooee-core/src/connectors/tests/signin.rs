use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use serde_json::json;

use super::fake::{Answer, FILES, Seen, Web, item, json, pairs};
use crate::{
    connectors::Connectors,
    mcp::{AuthKind, Server},
};

/// `x` as JSON, to read it as the wire has it.
fn v(x: impl serde::Serialize) -> serde_json::Value {
    serde_json::to_value(x).unwrap()
}

#[derive(Default)]
struct Fake {
    codes: HashMap<String, (String, String)>,
    refresh_refused: bool,
    refresh_down: bool,
    tokens: Vec<HashMap<String, String>>,
    revoked: Vec<String>,
    issued: usize,
}

const BASE: &str = "http://127.0.0.1:9";

fn issue(f: &mut Fake) -> serde_json::Value {
    f.issued += 1;
    let n = f.issued;
    json!({ "access_token": format!("acc-{n}"), "refresh_token": format!("ref-{n}"), "expires_in": 3600 })
}

fn token(f: &mut Fake, form: &HashMap<String, String>) -> Answer {
    f.tokens.push(form.clone());
    let ok = match form["grant_type"].as_str() {
        "authorization_code" => f.codes.remove(&form["code"]).is_some_and(|(ch, redirect)| {
            crate::connectors::challenge(&form["code_verifier"]) == ch
                && form["redirect_uri"] == redirect
                && form["client_id"] == "cooee-1"
                && form["resource"] == format!("{BASE}/mcp")
        }),
        _ => !f.refresh_refused && form["refresh_token"] == format!("ref-{}", f.issued),
    };
    if f.refresh_down && form["grant_type"] == "refresh_token" {
        return json(503, &json!({ "error": "temporarily_unavailable" }));
    }
    if ok {
        json(200, &issue(f))
    } else {
        json(400, &json!({ "error": "invalid_grant" }))
    }
}

fn answer(fake: &Mutex<Fake>, s: &Seen) -> Answer {
    let mut f = fake.lock().unwrap();
    let form = pairs(&s.body);
    let path = s.url.strip_prefix(BASE).unwrap_or(&s.url);
    match (s.method.as_str(), path) {
        ("GET", "/.well-known/oauth-protected-resource/mcp") => json(
            200,
            &json!({ "resource": format!("{BASE}/mcp"), "authorization_servers": [BASE] }),
        ),
        ("GET", "/.well-known/oauth-authorization-server") => json(
            200,
            &json!({ "issuer": BASE, "authorization_endpoint": format!("{BASE}/authorize"),
                    "token_endpoint": format!("{BASE}/token"), "registration_endpoint": format!("{BASE}/register"),
                    "revocation_endpoint": format!("{BASE}/revoke") }),
        ),
        ("POST", "/register") => json(201, &json!({ "client_id": "cooee-1" })),
        ("POST", "/token") => token(&mut f, &form),
        ("POST", "/revoke") => {
            f.revoked.push(form["token"].clone());
            json(200, &json!({}))
        }
        _ => json(404, &json!({})),
    }
}

fn setup(name: &str, auth: Option<AuthKind>) -> (PathBuf, Connectors, Server, Arc<Mutex<Fake>>) {
    let data = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-connectors-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&data).ok();
    fs::create_dir_all(&data).unwrap();
    let fake = Arc::new(Mutex::new(Fake::default()));
    let f = Arc::clone(&fake);
    let web = Arc::new(Web::new(move |s| answer(&f, s)));
    let issuer = if auth == Some(AuthKind::OAuth) {
        BASE.to_owned()
    } else {
        String::new()
    };
    let s = Server {
        name: "acme".to_owned(),
        kind: "http".to_owned(),
        url: format!("{BASE}/mcp"),
        auth,
        issuer,
        enabled: true,
        ..Server::default()
    };
    (data.clone(), Connectors::new(&data, FILES, web), s, fake)
}

const ORIGIN: (&str, &str) = ("http://127.0.0.1:4747", "127.0.0.1:4747");
const T0: u64 = 1_800_000_000_000;
const HOUR: u64 = 3_600_000;

fn begin(c: &Connectors, s: &Server, fake: &Mutex<Fake>, code: &str) -> String {
    let started = v(c.signin(s, "main", ORIGIN, T0).unwrap());
    let open = started["open"].as_str().unwrap();
    let q = pairs(open.split_once('?').unwrap().1);
    assert_eq!(
        (
            q["code_challenge_method"].as_str(),
            q["redirect_uri"].as_str(),
            started["until"].as_str()
        ),
        (
            "S256",
            "http://127.0.0.1:4747/connectors/callback",
            Some("cooee")
        )
    );
    let redirect = q["redirect_uri"].clone();
    fake.lock()
        .unwrap()
        .codes
        .insert(code.to_owned(), (q["code_challenge"].clone(), redirect));
    q["state"].clone()
}

#[test]
fn signs_in_with_pkce_refreshes_before_expiry_and_signs_out_with_a_revoke() {
    let (data, c, s, fake) = setup("signin", Some(AuthKind::OAuth));
    let state = begin(&c, &s, &fake, "code-1");
    let flow = c.callback(&state, Ok("code-1"), T0 + 1000).unwrap();
    assert_eq!(v(c.flow(&flow, T0 + 2000).unwrap())["state"], "signed_in");
    assert_eq!(
        c.callback(&state, Ok("code-1"), T0 + 3000),
        None,
        "a used state"
    );
    let file = fs::read_to_string(data.join("connectors.json")).unwrap();
    assert!(
        file.contains("\"signed_in\"") && !file.contains("acc-1") && !file.contains("ref-1"),
        "{file}"
    );
    assert!(
        fs::read_to_string(item(&data, "connector.acme.main"))
            .unwrap()
            .contains("acc-1")
    );
    refreshes_only_near_expiry(&c, &s, &fake);
    signs_out_with_a_revoke(&data, &c, &s, &fake);
}

fn refreshes_only_near_expiry(c: &Connectors, s: &Server, fake: &Mutex<Fake>) {
    let bearer = |n: &str| ("Authorization".to_owned(), format!("Bearer acc-{n}"));
    assert_eq!(c.credential(s, "main", T0 + HOUR / 2).unwrap(), bearer("1"));
    assert_eq!(
        fake.lock().unwrap().tokens.len(),
        1,
        "no refresh while fresh"
    );
    assert_eq!(
        c.credential(s, "main", T0 + HOUR - 30_000).unwrap(),
        bearer("2")
    );
    let last = fake.lock().unwrap().tokens.last().cloned().unwrap();
    assert_eq!(
        (last["grant_type"].as_str(), last["refresh_token"].as_str()),
        ("refresh_token", "ref-1")
    );
    assert_eq!(
        c.credential(s, "main", T0 + HOUR).unwrap(),
        bearer("2"),
        "the new token holds"
    );
}

fn signs_out_with_a_revoke(data: &Path, c: &Connectors, s: &Server, fake: &Mutex<Fake>) {
    let said = c.signout("acme", "main").unwrap();
    assert!(said.contains("revoked"), "{said}");
    assert_eq!(fake.lock().unwrap().revoked, ["ref-2"]);
    assert!(!item(data, "connector.acme.main").exists());
    assert!(
        !fs::read_to_string(data.join("connectors.json"))
            .unwrap()
            .contains("acme")
    );
    assert!(
        c.credential(s, "main", T0)
            .unwrap_err()
            .contains("needs sign-in")
    );
    assert!(
        c.signout("acme", "main")
            .unwrap()
            .contains("isn't signed in")
    );
}

#[test]
fn a_stale_unknown_or_unchecked_sign_in_is_refused_and_a_refused_refresh_needs_sign_in() {
    let (_data, c, s, fake) = setup("stale", Some(AuthKind::OAuth));
    let state = begin(&c, &s, &fake, "code-1");
    assert_eq!(
        c.callback(&state, Ok("code-1"), T0 + 11 * 60_000),
        None,
        "a stale state"
    );
    assert_eq!(
        c.callback(&state, Ok("code-1"), T0 + 1000),
        None,
        "ended by the stale try"
    );
    assert_eq!(c.callback("made-up", Ok("code-1"), T0), None);
    assert_eq!(c.callback("", Ok("code-1"), T0), None);
    assert!(fake.lock().unwrap().tokens.is_empty(), "nothing exchanged");

    let state = begin(&c, &s, &fake, "code-2");
    fake.lock().unwrap().codes.insert(
        "code-2".to_owned(),
        ("another-challenge".to_owned(), String::new()),
    );
    let flow = c.callback(&state, Ok("code-2"), T0).unwrap();
    let ended = v(c.flow(&flow, T0).unwrap());
    assert_eq!(
        (ended["state"].as_str(), ended["why"].as_str()),
        (
            Some("failed"),
            Some("the sign-in server refused (400): invalid_grant")
        )
    );

    let state = begin(&c, &s, &fake, "code-3");
    let denied = c.callback(&state, Err("access_denied"), T0).unwrap();
    assert_eq!(
        v(c.flow(&denied, T0).unwrap())["why"],
        "the service said: access_denied"
    );

    let state = begin(&c, &s, &fake, "code-4");
    c.callback(&state, Ok("code-4"), T0).unwrap();
    fake.lock().unwrap().refresh_refused = true;
    assert!(
        c.credential(&s, "main", T0 + HOUR)
            .unwrap_err()
            .contains("needs sign-in")
    );
    let list = v(c.list(&[s], &[]).unwrap());
    assert_eq!(
        list["connectors"][0]["accounts"][0]["state"],
        "needs_sign_in"
    );
}

#[test]
fn a_token_is_pasted_once_and_sent_in_its_header() {
    let (data, c, s, _) = setup("token", Some(AuthKind::Token));
    let flow = c
        .signin(&s, "main", ("https://evil.example", "x"), T0)
        .unwrap()
        .flow;
    assert!(c.paste("acme", &flow, "line\nbreak", T0).is_err());
    c.paste("acme", &flow, "tok-1", T0).unwrap();
    assert!(
        c.paste("acme", &flow, "tok-2", T0).is_err(),
        "a flow is used once"
    );
    assert_eq!(
        c.credential(&s, "main", T0).unwrap(),
        ("Authorization".to_owned(), "Bearer tok-1".to_owned())
    );
    assert!(
        !fs::read_to_string(data.join("connectors.json"))
            .unwrap()
            .contains("tok-1")
    );
    let oauth = Server {
        auth: Some(AuthKind::OAuth),
        issuer: "https://a.example".to_owned(),
        ..s
    };
    let e = c
        .signin(
            &oauth,
            "main",
            ("http://mac.tailnet.example", "mac.tailnet.example"),
            T0,
        )
        .unwrap_err();
    assert!(e.contains("tailscale serve"), "{e}");
    assert!(c.signin(&oauth, "../x", ORIGIN, T0).is_err());
}

#[test]
fn a_flow_exchanging_its_code_still_waits() {
    let (_data, c, s, fake) = setup("exchanging", Some(AuthKind::OAuth));
    let state = begin(&c, &s, &fake, "code-1");
    let flow = c.taken(&state, T0 + 1000).unwrap();
    let now = v(c.flow(&flow, T0 + 1000).unwrap());
    assert_eq!(
        (now["state"].as_str(), now["why"].as_str()),
        (Some("waiting"), None)
    );
}

#[test]
fn a_refresh_the_server_is_too_busy_for_keeps_the_account_signed_in() {
    let (_data, c, s, fake) = setup("busy", Some(AuthKind::OAuth));
    let state = begin(&c, &s, &fake, "code-1");
    c.callback(&state, Ok("code-1"), T0).unwrap();
    let state_of = |c: &Connectors| {
        v(c.list(std::slice::from_ref(&s), &[]).unwrap())["connectors"][0]["accounts"][0]["state"]
            .clone()
    };
    fake.lock().unwrap().refresh_down = true;
    let busy = c.credential(&s, "main", T0 + HOUR).unwrap_err();
    assert!(
        busy.contains("(503)") && !busy.contains("needs sign-in"),
        "{busy}"
    );
    assert_eq!(state_of(&c), "signed_in");
    fake.lock().unwrap().refresh_down = false;
    fake.lock().unwrap().refresh_refused = true;
    c.credential(&s, "main", T0 + HOUR).unwrap_err();
    assert_eq!(state_of(&c), "needs_sign_in");
    fake.lock().unwrap().refresh_refused = false;
    assert_eq!(
        c.credential(&s, "main", T0 + HOUR).unwrap().1,
        "Bearer acc-2"
    );
    assert_eq!(
        state_of(&c),
        "signed_in",
        "a later refresh signs it back in"
    );
}
