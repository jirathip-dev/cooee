//! The passkey ceremonies: saving a key, signing back in, a forged or unknown key, and each check a ceremony makes.

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use p256::{
    SecretKey,
    ecdsa::{Signature, SigningKey},
};
use serde_json::json;
use sha2::Sha256;

use super::*;

/// A fake platform authenticator: one P-256 passkey signing for [`HOST`], as legacy's tests/support/passkey.rs.
pub(super) struct Authenticator {
    key: SigningKey,
    id: String,
}

impl Authenticator {
    fn new(seed: u8) -> Self {
        Self {
            key: SigningKey::from(SecretKey::from_slice(&[seed; 32]).unwrap()),
            id: B64.encode([seed; 16]),
        }
    }

    fn signed(&self, kind: &str, challenge: &str, flags: u8) -> (Vec<u8>, Vec<u8>, String) {
        let origin = format!("http://{HOST}");
        let client = json!({ "type": kind, "challenge": challenge, "origin": origin });
        let client = client.to_string().into_bytes();
        let mut auth = Sha256::digest(rp_id(HOST)).to_vec();
        auth.extend([flags, 0, 0, 0, 1]);
        let mut msg = auth.clone();
        msg.extend(Sha256::digest(&client));
        let sig: Signature = self.key.sign(&msg);
        (auth, client, B64.encode(sig.to_der().as_bytes()))
    }

    fn create(&self, challenge: &str) -> NewPasskey {
        let (auth, client, _) = self.signed("webauthn.create", challenge, 0x05);
        let mut spki = vec![
            0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
        ];
        spki.extend(self.key.verifying_key().to_sec1_point(false).as_bytes());
        NewPasskey {
            id: self.id.clone(),
            key: B64.encode(spki),
            client: B64.encode(client),
            auth: B64.encode(auth),
        }
    }

    fn get(&self, challenge: &str) -> Assertion {
        let (auth, client, sig) = self.signed("webauthn.get", challenge, 0x05);
        Assertion {
            id: self.id.clone(),
            client: B64.encode(client),
            auth: B64.encode(auth),
            sig,
        }
    }
}

#[test]
fn a_passkey_saved_on_a_paired_device_signs_a_device_back_in_and_a_forged_one_does_not() {
    let (d, p) = (devices("passkey"), Pairing::default());
    let token = d.claim(&d.pair(0).unwrap(), "Mac", 0).unwrap().unwrap();
    let me = d.find(&token, 0).unwrap().unwrap();
    let h = from("local");
    let phone = Authenticator::new(7);
    let saved = p.register(&d, (&h, &me), phone.create(&p.challenge(1).unwrap()), 1);
    assert_eq!(saved.unwrap(), Ok(()));
    assert_eq!(d.passkeys().unwrap()[0].device, me.id);

    let signed = phone.get(&p.challenge(2).unwrap());
    let token = p.sign_in(&d, &h, &signed, 3).unwrap().unwrap();
    let back = d.find(&token, 3).unwrap().unwrap();
    assert_eq!(back.label, "iPhone");
    let key = &d.passkeys().unwrap()[0];
    assert_eq!(
        (key.used, key.device.as_str()),
        (3, back.id.as_str()),
        "the key is the new device's"
    );
    assert_eq!(
        p.sign_in(&d, &h, &signed, 4).unwrap(),
        Err("That passkey request ran out: try again."),
        "a challenge is used once"
    );
    let other = Authenticator::new(9).get(&p.challenge(5).unwrap());
    let why = p.sign_in(&d, &h, &other, 5).unwrap().unwrap_err();
    assert!(
        why.contains("No passkey for this cooee on this device"),
        "{why}"
    );
    let mut forged = phone.get(&p.challenge(6).unwrap());
    forged.sig = Authenticator::new(7).signed("webauthn.get", "x", 0x05).2;
    assert_eq!(
        p.assert(&d, &h, &forged, 6).unwrap(),
        Err("That passkey's signature doesn't check out.")
    );
    assert!(d.remove_passkey(&phone.id).unwrap());
    let gone = phone.get(&p.challenge(7).unwrap());
    assert!(p.sign_in(&d, &h, &gone, 7).unwrap().is_err());
}

#[test]
fn a_ceremony_needs_its_kind_an_open_challenge_this_site_and_face_id() {
    let (d, pairing) = (devices("ceremony"), Pairing::default());
    let me = d
        .find(&d.claim(&d.pair(0).unwrap(), "x", 0).unwrap().unwrap(), 0)
        .unwrap()
        .unwrap();
    let key = Authenticator::new(3);
    let h = from("local");
    let check = |kind: &str, (auth, client): (&[u8], &[u8]), h: &Headers<'_>| {
        pairing.ceremony(h, kind, (client, auth), 1)
    };
    let c = pairing.challenge(1).unwrap();
    let (auth, client, _) = key.signed("webauthn.get", &c, 0x05);
    assert_eq!(
        check("webauthn.create", (&auth, &client), &h),
        Err("That passkey request ran out: try again.")
    );
    let c = pairing.challenge(1).unwrap();
    let (auth, client, _) = key.signed("webauthn.get", &c, 0x05);
    let elsewhere = Headers {
        host: Some("evil.example"),
        ..h
    };
    assert_eq!(
        check("webauthn.get", (&auth, &client), &elsewhere),
        Err("That passkey is for another site.")
    );
    let c = pairing.challenge(1).unwrap();
    let (auth, client, _) = key.signed("webauthn.get", &c, 0x01);
    assert_eq!(
        check("webauthn.get", (&auth, &client), &h),
        Err("That passkey wasn't checked with Face ID or a passcode.")
    );
    assert_eq!(
        check("webauthn.get", (b"", b"{"), &h),
        Err("That passkey answer isn't readable.")
    );
    let c = pairing.challenge(1).unwrap();
    assert!(!pairing.take(&c, 1 + CHALLENGE_TTL), "a challenge runs out");
    let mut bad = key.create(&pairing.challenge(1).unwrap());
    bad.key = B64.encode([1, 2, 3]);
    assert_eq!(
        pairing.register(&d, (&h, &me), bad, 1).unwrap(),
        Err("That passkey isn't a P-256 key.")
    );
    let mut bad = key.create(&pairing.challenge(1).unwrap());
    bad.id = String::new();
    assert_eq!(
        pairing.register(&d, (&h, &me), bad, 1).unwrap(),
        Err("That passkey has no id.")
    );
    assert_eq!(d.passkeys().unwrap(), []);
}

#[test]
fn a_flood_of_open_challenges_keeps_a_paired_devices_challenge() {
    let pairing = Pairing::default();
    let owner = pairing.owned_challenge(1).unwrap();
    let first_open = pairing.challenge(1).unwrap();
    for _ in 0..CHALLENGES * 4 {
        pairing.challenge(1).unwrap();
    }
    assert!(
        !pairing.take(&first_open, 1),
        "open ones push each other out"
    );
    assert!(pairing.take(&owner, 1), "but not the owner's");
}

#[test]
fn terminal_unlock_needs_a_passkey_is_per_device_and_expires_after_ten_idle_minutes() {
    use super::TERMINAL_IDLE;

    let (d, p) = (devices("terminal-unlock"), Pairing::default());
    let tok_a = d.claim(&d.pair(0).unwrap(), "Mac", 0).unwrap().unwrap();
    let dev_a = d.find(&tok_a, 0).unwrap().unwrap();
    let tok_b = d.claim(&d.pair(1).unwrap(), "iPhone", 1).unwrap().unwrap();
    let dev_b = d.find(&tok_b, 1).unwrap().unwrap();
    let h = from("local");
    let key = Authenticator::new(11);
    assert_eq!(
        p.register(
            &d,
            (&h, &dev_a),
            key.create(&p.owned_challenge(2).unwrap()),
            2
        )
        .unwrap(),
        Ok(())
    );

    assert!(!p.terminal_open(&dev_a.id, 3));
    assert!(!p.touch_terminal(&dev_a.id, 3));

    // Unknown passkey fails and keeps the device locked.
    let bad = Authenticator::new(12).get(&p.owned_challenge(3).unwrap());
    assert!(
        p.unlock_terminal(&d, &h, &dev_a.id, &bad, 3)
            .unwrap()
            .is_err()
    );
    assert!(!p.terminal_open(&dev_a.id, 3));

    // Valid passkey unlocks device A only, not device B.
    let good = key.get(&p.owned_challenge(10).unwrap());
    assert_eq!(
        p.unlock_terminal(&d, &h, &dev_a.id, &good, 10).unwrap(),
        Ok(())
    );
    assert!(p.terminal_open(&dev_a.id, 10));
    assert!(!p.terminal_open(&dev_b.id, 10));

    // Activity refreshes the 10-minute idle deadline.
    let mid = 10 + TERMINAL_IDLE / 2;
    assert!(p.touch_terminal(&dev_a.id, mid));
    assert!(p.terminal_open(&dev_a.id, mid + TERMINAL_IDLE - 1));

    // Ten idle minutes lock the terminal until a fresh passkey unlocks it again.
    let expired = mid + TERMINAL_IDLE;
    assert!(!p.terminal_open(&dev_a.id, expired));
    assert!(!p.touch_terminal(&dev_a.id, expired));

    let again = key.get(&p.owned_challenge(expired).unwrap());
    assert_eq!(
        p.unlock_terminal(&d, &h, &dev_a.id, &again, expired)
            .unwrap(),
        Ok(())
    );
    assert!(p.terminal_open(&dev_a.id, expired));
    p.lock_terminal(&dev_a.id);
    assert!(!p.terminal_open(&dev_a.id, expired));
}
