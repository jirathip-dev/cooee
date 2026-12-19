//! The gate: this cooee's own names and origins, then a paired device, the open calls, the pair screens or a request.

use std::net::{IpAddr, Ipv4Addr};

use super::*;

#[test]
fn a_foreign_host_or_origin_is_refused_even_paired() {
    let d = devices("gate");
    let names = names(
        IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        &["phone.tailnet.example".to_owned()],
    );
    assert_eq!(
        names,
        ["localhost", "127.0.0.1", "[::1]", "phone.tailnet.example"]
    );
    assert!(ours(&names, "[::1]:4747") && ours(&names, "PHONE.tailnet.example"));
    let token = d.claim(&d.pair(0).unwrap(), "x", 0).unwrap().unwrap();
    let jar = format!("cooee={token}");
    let paired = Headers {
        host: Some("localhost:4747"),
        cookie: Some(&jar),
        ..Headers::default()
    };
    let go = |h: &Headers<'_>, path: &str| pass((&names, &d), h, (path, None), 1);
    assert!(matches!(go(&paired, "/threads"), Pass::Paired(_)));
    let origin = Headers {
        origin: Some("https://phone.tailnet.example"),
        ..paired
    };
    assert!(matches!(go(&origin, "/threads"), Pass::Paired(_)));
    let foreign = Pass::Refused(403, "forbidden: foreign Host or Origin");
    for h in [
        Headers {
            host: Some("evil.example:4747"),
            ..paired
        },
        Headers {
            origin: Some("http://evil.example"),
            ..paired
        },
        Headers {
            origin: Some("null"),
            ..paired
        },
        Headers {
            host: None,
            ..paired
        },
    ] {
        assert_eq!(go(&h, "/threads"), foreign, "{h:?}");
    }
}

#[test]
fn an_unpaired_device_gets_only_the_pairing_calls_its_screens_and_its_open_requests_stream() {
    let d = devices("gate-open");
    let names = names(IpAddr::V4(Ipv4Addr::UNSPECIFIED), &[]);
    let paired = Headers {
        host: Some("localhost:4747"),
        ..Headers::default()
    };
    let go = |h: &Headers<'_>, path: &str| pass((&names, &d), h, (path, None), 1);
    let stranger = Headers {
        cookie: None,
        ..paired
    };
    assert_eq!(go(&stranger, "/pair"), Pass::Open);
    assert_eq!(go(&stranger, "/mcp/agent/x"), Pass::Open);
    let token = d.claim(&d.pair(1).unwrap(), "x", 1).unwrap().unwrap();
    let jar = format!("cooee={token}");
    let mine = Headers {
        cookie: Some(&jar),
        ..stranger
    };
    assert!(
        matches!(go(&mine, "/passkey/challenge"), Pass::Paired(_)),
        "an open call from a paired device is its"
    );
    assert_eq!(go(&stranger, "/screens/pair"), Pass::Unpaired);
    assert_eq!(
        go(&stranger, "/stream"),
        Pass::Refused(401, "pair this device first")
    );
    let (_, claim) = d.ask("x", 1).unwrap().unwrap();
    let asks = format!("cooee_claim={claim}");
    let asking = Headers {
        cookie: Some(&asks),
        ..stranger
    };
    assert_eq!(go(&asking, "/stream/t1"), Pass::Asking(claim));
    assert_eq!(
        go(&asking, "/threads"),
        Pass::Refused(
            401,
            "pair this device first: run `cooee pair` on the machine"
        )
    );
    let line = pass((&names, &d), &stranger, ("/pair", Some("localhost")), 1);
    assert_eq!(
        pass(
            (&names, &d),
            &Headers {
                host: None,
                ..stranger
            },
            ("/pair", Some("localhost")),
            1
        ),
        line
    );
}
