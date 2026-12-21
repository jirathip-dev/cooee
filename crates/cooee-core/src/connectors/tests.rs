mod builtin;
mod fake;
mod rpc;
mod signin;
mod upstream;

use super::{entry::FILES, *};

const GOOD: &str = r#"label = "Thing"
publisher = "Thing Inc."
url = "https://mcp.thing.example/mcp"
transport = "http"
leaves = "What the persona asks for."
reviewed = 2026-11-17

[auth]
kind = "oauth"
issuer = "https://mcp.thing.example"
scopes = ["read"]
client = "registered"

[tools]
read = ["list"]
write = ["make"]
never = ["drop"]
"#;

#[test]
fn an_entry_parses_and_classes_its_tools() {
    let e = parse("thing", GOOD).unwrap();
    assert_eq!(
        e.target,
        Target::Url {
            url: HttpsUrl("https://mcp.thing.example/mcp".to_owned()),
            transport: Transport::Http
        }
    );
    assert!(
        matches!(e.auth, Auth::OAuth { client: Client::Registered, ref issuer, .. }
        if issuer.as_ref().map(HttpsUrl::as_str) == Some("https://mcp.thing.example"))
    );
    assert_eq!(e.reviewed.to_string(), "2026-11-17");
    let class = |t| e.tools.class(t);
    assert_eq!(
        [class("list"), class("make"), class("drop"), class("new")],
        [Class::Read, Class::Write, Class::Never, Class::Write]
    );
}

#[test]
fn a_bad_entry_is_refused_with_its_line() {
    for (bad, line, says) in [
        (
            GOOD.replace(
                "https://mcp.thing.example/mcp",
                "http://mcp.thing.example/mcp",
            ),
            3,
            "isn't an https URL",
        ),
        (
            GOOD.replace("never = [\"drop\"]", "never = [\"list\"]"),
            14,
            "in two lists",
        ),
        (GOOD.replace("transport", "colour"), 4, "unknown field"),
        (
            GOOD.replace("kind = \"oauth\"", "kind = \"magic\""),
            9,
            "magic",
        ),
    ] {
        let e = parse("thing", &bad).unwrap_err();
        assert!(
            e.starts_with("connectors/thing.toml: ")
                && e.contains(&format!("line {line}"))
                && e.contains(says),
            "{e}"
        );
    }
    let e = parse("thing", &GOOD.replace("2026-11-17", "2026-11-17T10:00:00")).unwrap_err();
    assert!(e.contains("`reviewed` is a date"), "{e}");
    for bad in [
        GOOD.replace(
            "transport = \"http\"",
            "transport = \"http\"\nbuiltin = \"gmail\"",
        ),
        GOOD.replace("transport = \"http\"", ""),
    ] {
        let e = parse("thing", &bad).unwrap_err();
        assert!(e.contains("one of `transport` and `builtin`"), "{e}");
    }
    assert!(parse("Thing", GOOD).is_err());
    assert!(HttpsUrl::try_from("http://localhost:8080/mcp".to_owned()).is_ok());
    assert!(HttpsUrl::try_from("http://localhost.evil.example/mcp".to_owned()).is_err());
}

#[test]
fn every_embedded_entry_parses() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../connectors");
    let mut on_disk: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| {
            let p = e.ok()?.path();
            (p.extension() == Some("toml".as_ref()))
                .then(|| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
                .flatten()
        })
        .collect();
    on_disk.sort();
    let embedded: Vec<&str> = FILES.iter().map(|(name, _)| *name).collect();
    assert_eq!(embedded, on_disk);
    for (name, text) in FILES {
        parse(name, text).unwrap();
    }
    assert_eq!(catalogue().len(), FILES.len());
    assert!(entry("github").is_some_and(|e| matches!(e.auth, Auth::Token { .. })));
}

#[test]
fn the_sign_in_half_reads_metadata_and_builds_the_url() {
    assert_eq!(
        challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    let (verifier, ch) = pkce(&[7; 32]);
    assert_eq!(
        (verifier.len(), ch, verifier.contains('=')),
        (43, challenge(&verifier), false)
    );
    let url = HttpsUrl("https://mcp.thing.example/v1/mcp".to_owned());
    assert_eq!(
        resource_metadata(&url),
        [
            "https://mcp.thing.example/.well-known/oauth-protected-resource/v1/mcp",
            "https://mcp.thing.example/.well-known/oauth-protected-resource"
        ]
    );
    let issuer =
        issuer_of(&serde_json::json!({ "authorization_servers": ["https://auth.thing.example"] }))
            .unwrap();
    assert_eq!(
        issuer_metadata(&issuer),
        [
            "https://auth.thing.example/.well-known/oauth-authorization-server",
            "https://auth.thing.example/.well-known/openid-configuration"
        ]
    );
    assert!(
        issuer_of(&serde_json::json!({ "authorization_servers": ["http://evil.example"] }))
            .is_err()
    );
    let doc = serde_json::json!({
        "issuer": "https://auth.thing.example/",
        "authorization_endpoint": "https://auth.thing.example/authorize",
        "token_endpoint": "https://auth.thing.example/token",
        "revocation_endpoint": "https://auth.thing.example/revoke",
    });
    let e = Endpoints::read(&issuer, &doc).unwrap();
    assert_eq!((e.register, e.revoke.is_some()), (None, true));
    let other = HttpsUrl("https://other.example".to_owned());
    assert!(
        Endpoints::read(&other, &doc)
            .unwrap_err()
            .contains("isn't https://other.example's")
    );
    let open = authorize_url(
        &e.authorize,
        ("c 1", "https://mac.tailnet.example/connectors/callback"),
        ("st", "ch"),
        &["read".to_owned(), "write".to_owned()],
        url.as_str(),
    );
    assert_eq!(
        open,
        "https://auth.thing.example/authorize?response_type=code&client_id=c%201\
         &redirect_uri=https%3A%2F%2Fmac.tailnet.example%2Fconnectors%2Fcallback&state=st&code_challenge=ch\
         &code_challenge_method=S256&resource=https%3A%2F%2Fmcp.thing.example%2Fv1%2Fmcp&scope=read%20write"
    );
}
