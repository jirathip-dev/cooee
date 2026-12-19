//! A fake platform authenticator (legacy `tests/support/passkey.rs`): one P-256 passkey signing for this server's
//! origin, so a test can save it and approve with "Face ID".

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use cooee_core::{
    api::{Challenge, Said},
    pairing::{Assertion, NewPasskey},
};
use p256::{
    SecretKey,
    ecdsa::{Signature, SigningKey, signature::Signer},
};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::Cooee;

/// One passkey for `host`.
pub struct Authenticator {
    key: SigningKey,
    id: String,
    host: String,
}

impl Authenticator {
    pub fn new(c: &Cooee) -> Self {
        Self {
            key: SigningKey::from(SecretKey::from_slice(&[7; 32]).unwrap()),
            id: B64.encode([7; 16]),
            host: c.addr.clone(),
        }
    }

    fn signed(&self, kind: &str, c: &Cooee) -> (Vec<u8>, Vec<u8>, String) {
        let challenge: Challenge = c.post("/passkey/challenge", &json!({}));
        let client = json!({ "type": kind, "challenge": challenge.challenge, "origin": format!("http://{}", self.host) });
        let client = client.to_string().into_bytes();
        let mut auth = Sha256::digest(self.host.split(':').next().unwrap()).to_vec();
        auth.extend([0x05, 0, 0, 0, 1]);
        let mut msg = auth.clone();
        msg.extend(Sha256::digest(&client));
        let sig: Signature = self.key.sign(&msg);
        (auth, client, B64.encode(sig.to_der().as_bytes()))
    }

    /// Saves the passkey for the paired device `c`.
    pub fn save(&self, c: &Cooee) {
        let (auth, client, _) = self.signed("webauthn.create", c);
        let mut spki = vec![
            0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01,
        ];
        spki.extend([
            0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
        ]);
        spki.extend(self.key.verifying_key().to_sec1_point(false).as_bytes());
        let key = NewPasskey {
            id: self.id.clone(),
            key: B64.encode(spki),
            client: B64.encode(client),
            auth: B64.encode(auth),
        };
        let said: Said = c.post("/passkeys", &key);
        assert_eq!(said.text, "passkey saved");
    }

    /// `navigator.credentials.get` after Face ID.
    pub fn get(&self, c: &Cooee) -> Assertion {
        let (auth, client, sig) = self.signed("webauthn.get", c);
        Assertion {
            id: self.id.clone(),
            client: B64.encode(client),
            auth: B64.encode(auth),
            sig,
        }
    }
}
