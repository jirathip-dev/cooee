//! Codes and their tries, the passkey ceremonies and signatures, cookies and the gate.

use base64::Engine as _;
use p256::{
    SecretKey,
    ecdsa::{Signature, SigningKey, signature::Signer as _},
};
use sha2::{Digest as _, Sha256};

use super::{passkey::spki_point, *};
use crate::Devices;

mod gate;
mod passkeys;

const HOST: &str = "127.0.0.1:4747";

fn devices(name: &str) -> Devices {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-pairing-{name}-{}", std::process::id())),
    );
    std::fs::remove_dir_all(&dir).ok();
    Devices::new(&dir)
}

fn from(addr: &str) -> Headers<'_> {
    Headers {
        host: Some(HOST),
        forwarded: Some(addr),
        agent: Some("Mozilla/5.0 (iPhone)"),
        ..Headers::default()
    }
}

#[test]
fn a_der_signature_over_the_data_checks_out_and_a_changed_one_does_not() {
    let key = SigningKey::from(SecretKey::from_slice(&[7; 32]).unwrap());
    let point = key.verifying_key().to_sec1_point(false).as_bytes().to_vec();
    let (auth, client) = (b"auth-data".to_vec(), b"{\"client\":1}".to_vec());
    let mut msg = auth.clone();
    msg.extend_from_slice(&Sha256::digest(&client));
    let sig: Signature = key.sign(&msg);
    let der = sig.to_der();
    assert!(signed(&point, &auth, &client, der.as_bytes()));
    assert!(!signed(&point, b"other", &client, der.as_bytes()));
    assert!(!signed(&point, &auth, &client, &der.as_bytes()[1..]));
    let mut spki = vec![
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01,
    ];
    spki.extend([
        0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ]);
    spki.extend(&point);
    assert_eq!(spki_point(&spki), Some(&point[..]));
    assert_eq!(spki_point(&spki[1..]), None);
}

#[test]
fn a_wrong_expired_or_reused_code_says_so_and_five_wrong_a_minute_refuse_that_address() {
    let (d, p) = (devices("codes"), Pairing::default());
    let pin = d.pair(0).unwrap();
    let wrong = if pin == "000000" { "111111" } else { "000000" };
    let first = from("10.0.0.1, 203.0.113.2");
    assert_eq!(first.client(), "203.0.113.2");
    assert_eq!(
        p.try_code(&d, &first, wrong, 1).unwrap(),
        Tried::Wrong { left: 4 }
    );
    assert!(matches!(
        p.try_code(&d, &first, &pin, 1).unwrap(),
        Tried::Paired(_)
    ));
    assert_eq!(p.try_code(&d, &first, &pin, 1).unwrap(), Tried::Expired);

    let (d, p) = (devices("rate"), Pairing::default());
    let pin = d.pair(0).unwrap();
    let wrong = if pin == "000000" { "111111" } else { "000000" };
    let second = from("203.0.113.3");
    for left in (1..5).rev() {
        assert_eq!(
            p.try_code(&d, &second, wrong, 1_000).unwrap(),
            Tried::Wrong { left }
        );
    }
    assert_eq!(
        p.try_code(&d, &second, wrong, 1_000).unwrap(),
        Tried::Limited { wait: 60 }
    );
    let pin = d.pair(2_000).unwrap();
    assert_eq!(
        p.try_code(&d, &second, &pin, 31_000).unwrap(),
        Tried::Limited { wait: 30 }
    );
    let third = from("203.0.113.4");
    assert!(matches!(
        p.try_code(&d, &third, &pin, 31_000).unwrap(),
        Tried::Paired(_)
    ));
    let pin = d.pair(62_000).unwrap();
    assert!(
        matches!(
            p.try_code(&d, &second, &pin, 62_000).unwrap(),
            Tried::Paired(_)
        ),
        "a minute later the address may try again"
    );
    assert_eq!(digits(&["1 2", "3", "", "4a", "5", "6"]), "123456");
}

#[test]
fn cookies_are_strict_secure_over_https_and_read_back_by_name() {
    let plain = Headers::default();
    assert_eq!(
        plain.cookie("t"),
        "cooee=t; Path=/; Max-Age=31536000; HttpOnly; SameSite=Strict"
    );
    let https = Headers {
        origin: Some("https://mac.tailnet.example"),
        ..plain
    };
    assert_eq!(
        https.claim_cookie(Some("c")),
        "cooee_claim=c; Path=/; Max-Age=300; HttpOnly; SameSite=Strict; Secure"
    );
    assert!(
        https
            .claim_cookie(None)
            .starts_with("cooee_claim=; Path=/; Max-Age=0;")
    );
    let jar = Headers {
        cookie: Some("a=1; cooee_claim=abc; cooee=tok"),
        ..plain
    };
    assert_eq!(
        (jar.jar(COOKIE), jar.claim().as_deref()),
        (Some("tok"), Some("abc"))
    );
    let empty = Headers {
        cookie: Some("cooee_claim="),
        ..plain
    };
    assert_eq!(empty.claim(), None);
    let native = Headers {
        device: Some("Mac"),
        agent: Some("CFNetwork"),
        ..plain
    };
    assert_eq!(
        (native.agent(), native.client()),
        ("Mac".to_owned(), "local".to_owned())
    );
    let spoofed = Headers {
        device: Some("Toaster"),
        agent: Some("Mozilla (iPad)"),
        ..plain
    };
    assert_eq!(spoofed.agent(), "Mozilla (iPad)");
}

#[test]
fn a_pairing_link_carries_its_code_as_a_qr_code_for_this_host() {
    let d = devices("qr");
    let h = Headers {
        host: Some("mac.tailnet.example:443"),
        ..Headers::default()
    };
    let code = Code::open(&d, &h, 0).unwrap();
    assert_eq!(
        code.link,
        format!("https://mac.tailnet.example:443/pair?code={}", code.code)
    );
    assert_eq!(code.host, "mac.tailnet.example");
    assert!(
        code.svg.starts_with("<?xml") && code.svg.contains("<svg"),
        "{}",
        code.svg
    );
    assert!(d.code_open(1).unwrap());
}

#[test]
fn each_address_makes_only_so_many_requests_to_pair_while_one_holds() {
    use crate::devices::ASK_TTL;
    let pairing = Pairing::default();
    for _ in 0..ASKS_EACH {
        assert_eq!(pairing.may_ask("1.2.3.4", 1), Ok(()));
    }
    assert_eq!(pairing.may_ask("1.2.3.4", 1), Err(ASK_TTL / 1000));
    assert_eq!(
        pairing.may_ask("5.6.7.8", 1),
        Ok(()),
        "another address is apart"
    );
    pairing.unask("1.2.3.4", 1);
    assert_eq!(
        pairing.may_ask("1.2.3.4", 2),
        Ok(()),
        "a request never made is given back"
    );
    assert!(pairing.may_ask("1.2.3.4", 2).is_err());
    assert_eq!(pairing.may_ask("1.2.3.4", ASK_TTL + 1), Ok(()));
}

#[test]
fn an_ipv6_caller_is_counted_by_its_slash_64_but_a_tailnet_device_by_itself() {
    use super::bucket;
    let from = |f| Headers {
        forwarded: Some(f),
        ..Headers::default()
    };
    let a = from("2001:db8:1:2:aaaa::1").client();
    assert_eq!(a, "2001:db8:1:2::/64");
    assert_eq!(a, from("2001:db8:1:2:bbbb:cccc:dddd:eeee").client());
    assert_ne!(a, from("2001:db8:1:3::1").client());
    let tailnet = "fd7a:115c:a1e0:ab12:4843:cd96:626b:430b";
    assert_eq!(bucket(tailnet), tailnet);
    assert_ne!(
        bucket(tailnet),
        bucket("fd7a:115c:a1e0:ab12:4843:cd96:626b:430c")
    );
    assert_eq!(bucket("::ffff:10.0.0.7"), "10.0.0.7");
    assert_eq!(bucket("203.0.113.2"), "203.0.113.2");
    assert_eq!(bucket("not an address"), "not an address");
    let p = Pairing::default();
    for _ in 0..ASKS_EACH {
        assert_eq!(p.may_ask(&from("2001:db8::1").client(), 1), Ok(()));
    }
    assert!(
        p.may_ask(&from("2001:db8::2").client(), 1).is_err(),
        "a fresh address in the same /64 gets no fresh count"
    );
}

#[test]
fn cancelling_a_request_frees_its_place_but_not_the_callers_count_so_it_cant_notify_without_end() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-pairing-cancel-{}", std::process::id())),
    );
    std::fs::remove_dir_all(&dir).ok();
    let (d, p) = (Devices::new(&dir), Pairing::default());
    for at in 1..=u64::try_from(ASKS_EACH).unwrap() {
        assert_eq!(p.may_ask("1.2.3.4", at), Ok(()));
        let (_, claim) = d.ask("Mozilla (iPad)", at).unwrap().unwrap();
        d.cancel(&claim).unwrap();
    }
    assert_eq!(d.asking(9).unwrap(), [], "the store's places are free");
    assert!(
        p.may_ask("1.2.3.4", 9).is_err(),
        "the caller's count still holds"
    );
}
