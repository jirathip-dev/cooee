use std::io;
use std::path::Path;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use p256::{
    SecretKey,
    ecdsa::{Signature, SigningKey, signature::Signer as _},
};
use sha2::{Digest as _, Sha256};

use super::{Assertion, NewPasskey, b64, rp_id};

const P256_SPKI: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

/// A persistent P-256 signing key that proves the owner's device on protected approvals.
#[derive(Clone)]
pub struct DeviceKey {
    signing: SigningKey,
}

impl std::fmt::Debug for DeviceKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceKey")
            .field("id", &self.id())
            .finish_non_exhaustive()
    }
}

impl DeviceKey {
    /// Builds a device key from a 32-byte raw P-256 secret scalar.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let whole: &[u8; 32] = bytes.try_into().ok()?;
        let secret = SecretKey::from_slice(whole).ok()?;
        Some(Self {
            signing: SigningKey::from(secret),
        })
    }

    pub(crate) fn generate() -> io::Result<Self> {
        for _ in 0..8 {
            let bytes = crate::random(32)?;
            if let Some(key) = Self::from_bytes(&bytes) {
                return Ok(key);
            }
        }
        Err(io::Error::other("could not generate a P-256 device key"))
    }

    /// The device key kept under secret `name` in `folder`, if one was made; one that isn't a valid key is `InvalidData`, not a missing one.
    pub fn load(folder: &Path, name: &str) -> io::Result<Option<Self>> {
        let Some(encoded) = crate::secrets::get(folder, name)? else {
            return Ok(None);
        };
        let key = Self::from_bytes(&b64(&encoded));
        let damaged = || io::Error::new(io::ErrorKind::InvalidData, "The saved key is damaged.");
        key.map(Some).ok_or_else(damaged)
    }

    /// Loads the device key kept under secret `name` in `folder`, creating and saving one if absent.
    pub fn load_or_create(folder: &Path, name: &str) -> io::Result<Self> {
        if let Some(key) = Self::load(folder, name)? {
            return Ok(key);
        }
        let key = Self::generate()?;
        let encoded = B64.encode(key.signing.to_bytes());
        crate::secrets::set(folder, name, &encoded)?;
        Ok(key)
    }

    fn point(&self) -> Vec<u8> {
        self.signing
            .verifying_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec()
    }

    /// The credential id: base64url(SHA-256(uncompressed P-256 public point)).
    #[must_use]
    pub fn id(&self) -> String {
        B64.encode(Sha256::digest(self.point()))
    }

    #[must_use]
    pub(crate) fn spki_key(&self) -> String {
        let mut spki = Vec::with_capacity(P256_SPKI.len() + 65);
        spki.extend_from_slice(&P256_SPKI);
        spki.extend_from_slice(&self.point());
        B64.encode(spki)
    }

    /// Builds a `webauthn.create` registration payload for `challenge` against `server_url`.
    pub fn register(&self, challenge: &str, server_url: &str) -> Result<NewPasskey, String> {
        let (client, auth) = ceremony("webauthn.create", challenge, server_url)?;
        Ok(NewPasskey {
            id: self.id(),
            key: self.spki_key(),
            client: B64.encode(client),
            auth: B64.encode(auth),
        })
    }

    /// Signs a `webauthn.get` assertion for `challenge` against `server_url`.
    pub fn sign(&self, challenge: &str, server_url: &str) -> Result<Assertion, String> {
        let (client, auth) = ceremony("webauthn.get", challenge, server_url)?;
        let mut msg = Vec::with_capacity(auth.len() + 32);
        msg.extend_from_slice(&auth);
        msg.extend_from_slice(&Sha256::digest(&client));
        let sig: Signature = self.signing.sign(&msg);
        let der = sig.to_der();
        Ok(Assertion {
            id: self.id(),
            client: B64.encode(client),
            auth: B64.encode(auth),
            sig: B64.encode(der.as_bytes()),
        })
    }
}

fn ceremony(kind: &str, challenge: &str, server_url: &str) -> Result<(Vec<u8>, Vec<u8>), String> {
    let (origin, authority) = parse_origin(server_url)?;
    let client = serde_json::to_vec(&serde_json::json!({
        "type": kind,
        "challenge": challenge,
        "origin": origin,
    }))
    .map_err(|e| e.to_string())?;
    let mut auth = Vec::with_capacity(37);
    auth.extend_from_slice(&Sha256::digest(rp_id(&authority).as_bytes()));
    auth.extend_from_slice(&[0x05, 0, 0, 0, 0]);
    Ok((client, auth))
}

fn parse_origin(server_url: &str) -> Result<(String, String), String> {
    let trimmed = server_url.trim();
    let (scheme, rest) = trimmed
        .split_once("://")
        .ok_or_else(|| format!("server URL missing scheme: {trimmed}"))?;
    let raw_auth = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .trim();
    if raw_auth.is_empty() {
        return Err(format!("server URL missing host: {trimmed}"));
    }
    let authority = match (scheme, raw_auth.rsplit_once(':')) {
        ("http", Some((host, "80"))) | ("https", Some((host, "443"))) if !host.is_empty() => host,
        _ => raw_auth,
    };
    Ok((format!("{scheme}://{authority}"), authority.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pairing::{Headers, Pairing};
    use crate::{Device, Devices};

    #[test]
    fn device_key_registers_and_signs_for_server_ceremony() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-device-key-{}", std::process::id())),
        );
        std::fs::remove_dir_all(&dir).ok();
        let devices = Devices::new(&dir);
        let pairing = Pairing::default();
        let key = DeviceKey::from_bytes(&[9; 32]).unwrap();
        let headers = Headers {
            host: Some("127.0.0.1:4747"),
            origin: Some("http://127.0.0.1:4747"),
            ..Headers::default()
        };
        let me = Device {
            id: "d1".into(),
            label: "Mac".into(),
            hash: String::new(),
            created: 0,
            used: 0,
            by: String::new(),
        };
        let c1 = pairing.owned_challenge(1000).unwrap();
        let reg = key.register(&c1, "http://127.0.0.1:4747").unwrap();
        assert_eq!(
            pairing
                .register(&devices, (&headers, &me), reg, 1001)
                .unwrap(),
            Ok(())
        );
        let c2 = pairing.owned_challenge(1002).unwrap();
        let assertion = key.sign(&c2, "http://127.0.0.1:4747/").unwrap();
        assert_eq!(
            pairing
                .assert(&devices, &headers, &assertion, 1003)
                .unwrap(),
            Ok(())
        );
    }

    #[test]
    fn a_key_is_loaded_only_once_it_was_made() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-device-load-{}", std::process::id())),
        );
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("secrets")).unwrap();
        assert!(DeviceKey::load(&dir, "key").unwrap().is_none());
        let kept = B64.encode([9; 32]);
        crate::write_private(&dir.join("secrets/key"), kept.as_bytes()).unwrap();
        let mine = DeviceKey::from_bytes(&[9; 32]).unwrap().id();
        assert_eq!(DeviceKey::load(&dir, "key").unwrap().unwrap().id(), mine);
        assert_eq!(DeviceKey::load_or_create(&dir, "key").unwrap().id(), mine);
    }

    #[test]
    fn a_damaged_key_is_an_error_and_is_never_replaced() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-device-damaged-{}", std::process::id())),
        );
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("secrets")).unwrap();
        let file = dir.join("secrets/key");
        let (short, zero) = (B64.encode([9; 31]), B64.encode([0; 32]));
        for damaged in ["not a key!", &short, &zero] {
            crate::write_private(&file, damaged.as_bytes()).unwrap();
            let read = DeviceKey::load(&dir, "key").unwrap_err();
            assert_eq!(read.kind(), io::ErrorKind::InvalidData, "{damaged}");
            let made = DeviceKey::load_or_create(&dir, "key").unwrap_err();
            assert_eq!(made.kind(), io::ErrorKind::InvalidData, "{damaged}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), damaged);
        }
    }

    #[test]
    fn parse_origin_normalizes_default_ports() {
        assert_eq!(
            parse_origin("http://127.0.0.1:4747/api").unwrap(),
            ("http://127.0.0.1:4747".into(), "127.0.0.1:4747".into())
        );
        assert_eq!(
            parse_origin("https://mac.tail.example:443/").unwrap(),
            ("https://mac.tail.example".into(), "mac.tail.example".into())
        );
        assert_eq!(
            parse_origin("http://mac.local:80").unwrap(),
            ("http://mac.local".into(), "mac.local".into())
        );
    }
}
