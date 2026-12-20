//! The passkey ceremonies (`WebAuthn`, ES256): a challenge, the client data and authenticator data checks, a saved
//! key's P-256 point, an assertion's signature, signing a device back in and approving with Face ID.

use std::{io, sync::PoisonError};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier as _};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::{CHALLENGE_TTL, CHALLENGES, Headers, Pairing, TERMINAL_IDLE, rp_id};
use crate::{Credential, Device, Devices};

/// A `navigator.credentials.get` answer: the passkey's id and its client data, authenticator data and signature, base64url.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assertion {
    /// The credential id.
    pub id: String,
    /// The client data JSON.
    pub client: String,
    /// The authenticator data.
    pub auth: String,
    /// The DER signature over the authenticator data and the client data's hash.
    pub sig: String,
}

/// A `navigator.credentials.create` answer: the passkey's id, its SPKI public key, client data and authenticator data, base64url.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewPasskey {
    /// The credential id.
    pub id: String,
    /// The SPKI public key.
    pub key: String,
    /// The client data JSON.
    pub client: String,
    /// The authenticator data.
    pub auth: String,
}

#[derive(Deserialize)]
struct ClientData {
    #[serde(rename = "type")]
    kind: String,
    challenge: String,
    origin: String,
}

/// `s` decoded from base64url (padding ignored); empty when it isn't.
#[must_use]
pub fn b64(s: &str) -> Vec<u8> {
    B64.decode(s.trim_end_matches('=')).unwrap_or_default()
}

/// The 65-byte uncompressed P-256 point of a P-256 SPKI, else `None`.
#[must_use]
pub(crate) fn spki_point(spki: &[u8]) -> Option<&[u8]> {
    const P256: [u8; 26] = [
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ];
    spki.strip_prefix(&P256[..]).filter(|p| p.len() == 65)
}

/// Whether `sig` (DER) by P-256 point `key` signs `auth` followed by the SHA-256 of `client`.
#[must_use]
pub fn signed(key: &[u8], auth: &[u8], client: &[u8], sig: &[u8]) -> bool {
    let (Ok(key), Ok(sig)) = (VerifyingKey::from_sec1_bytes(key), Signature::from_der(sig)) else {
        return false;
    };
    let mut msg = auth.to_vec();
    msg.extend_from_slice(&Sha256::digest(client));
    key.verify(&msg, &sig).is_ok()
}

impl Pairing {
    /// A new challenge for an unpaired caller, good for 5 minutes (the 32 newest such are kept).
    pub fn challenge(&self, now: u64) -> io::Result<String> {
        self.challenge_by(false, now)
    }

    /// A new challenge for a paired device, good for 5 minutes: kept apart from the unpaired callers' (the 32
    /// newest of each are kept), so no flood of open challenges can push out the owner's mid Face ID.
    pub fn owned_challenge(&self, now: u64) -> io::Result<String> {
        self.challenge_by(true, now)
    }

    fn challenge_by(&self, paired: bool, now: u64) -> io::Result<String> {
        let c = B64.encode(crate::random(32)?);
        let mut all = self
            .challenges
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        all.retain(|(_, at, _)| at + CHALLENGE_TTL > now);
        if all.iter().filter(|(_, _, p)| *p == paired).count() >= CHALLENGES
            && let Some(i) = all.iter().position(|(_, _, p)| *p == paired)
        {
            all.remove(i);
        }
        all.push((c.clone(), now, paired));
        Ok(c)
    }

    /// Uses up `challenge`: whether it was open.
    pub fn take(&self, challenge: &str, now: u64) -> bool {
        let mut all = self
            .challenges
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let found = all
            .iter()
            .position(|(c, at, _)| c == challenge && at + CHALLENGE_TTL > now);
        found.map(|i| all.remove(i)).is_some()
    }

    /// Checks a ceremony of `kind` from request `h`: its challenge (used up), its origin, its relying party and that
    /// the user was present and verified; the owner's reason when not.
    pub(crate) fn ceremony(
        &self,
        h: &Headers<'_>,
        kind: &str,
        (client, auth): (&[u8], &[u8]),
        now: u64,
    ) -> Result<(), &'static str> {
        let c: ClientData =
            serde_json::from_slice(client).map_err(|_| "That passkey answer isn't readable.")?;
        let host = h.host();
        if c.kind != kind || !self.take(&c.challenge, now) {
            return Err("That passkey request ran out: try again.");
        }
        if c.origin != format!("https://{host}") && c.origin != format!("http://{host}") {
            return Err("That passkey is for another site.");
        }
        let hash = Sha256::digest(rp_id(host).as_bytes());
        if auth.len() < 37
            || auth.get(..32) != Some(&hash[..])
            || auth.get(32).is_none_or(|f| f & 0x05 != 0x05)
        {
            return Err("That passkey wasn't checked with Face ID or a passcode.");
        }
        Ok(())
    }

    /// Checks assertion `a` against the saved passkeys (marking the one used): the owner's reason when it fails.
    pub fn assert(
        &self,
        devices: &Devices,
        h: &Headers<'_>,
        a: &Assertion,
        now: u64,
    ) -> io::Result<Result<(), &'static str>> {
        let (client, auth) = (b64(&a.client), b64(&a.auth));
        if let Err(why) = self.ceremony(h, "webauthn.get", (&client, &auth), now) {
            return Ok(Err(why));
        }
        let Some(key) = devices.passkeys()?.into_iter().find(|k| k.id == a.id) else {
            return Ok(Err(
                "No passkey for this cooee on this device. Pair with a code instead.",
            ));
        };
        if !signed(&b64(&key.key), &auth, &client, &b64(&a.sig)) {
            return Ok(Err("That passkey's signature doesn't check out."));
        }
        devices.used_passkey(&key.id, now)?;
        Ok(Ok(()))
    }

    /// Signs the device behind request `h` back in with assertion `a`: its new token, or the owner's reason.
    pub fn sign_in(
        &self,
        devices: &Devices,
        h: &Headers<'_>,
        a: &Assertion,
        now: u64,
    ) -> io::Result<Result<String, &'static str>> {
        if let Err(why) = self.assert(devices, h, a, now)? {
            return Ok(Err(why));
        }
        Ok(Ok(devices.restore(&h.agent(), &a.id, now)?))
    }

    /// Saves passkey `p` made on paired device `me`: the owner's reason when it isn't a checked P-256 key with an id.
    pub fn register(
        &self,
        devices: &Devices,
        (h, me): (&Headers<'_>, &Device),
        p: NewPasskey,
        now: u64,
    ) -> io::Result<Result<(), &'static str>> {
        let (client, auth, spki) = (b64(&p.client), b64(&p.auth), b64(&p.key));
        if let Err(why) = self.ceremony(h, "webauthn.create", (&client, &auth), now) {
            return Ok(Err(why));
        }
        let Some(point) = spki_point(&spki).filter(|p| VerifyingKey::from_sec1_bytes(p).is_ok())
        else {
            return Ok(Err("That passkey isn't a P-256 key."));
        };
        if p.id.is_empty() || p.id.len() > 512 {
            return Ok(Err("That passkey has no id."));
        }
        devices.add_passkey(Credential {
            id: p.id,
            key: B64.encode(point),
            label: me.label.clone(),
            device: me.id.clone(),
            created: now,
            used: 0,
        })?;
        Ok(Ok(()))
    }

    /// Verifies passkey assertion `a` against any registered owner passkey and unlocks Shed Terminal for paired
    /// `device` for [`TERMINAL_IDLE`].
    pub fn unlock_terminal(
        &self,
        devices: &Devices,
        h: &Headers<'_>,
        device: &str,
        a: &Assertion,
        now: u64,
    ) -> io::Result<Result<(), &'static str>> {
        if let Err(why) = self.assert(devices, h, a, now)? {
            return Ok(Err(why));
        }
        let mut unlocks = self.unlocks.lock().unwrap_or_else(PoisonError::into_inner);
        unlocks.insert(device.to_owned(), now);
        Ok(Ok(()))
    }

    /// Whether `device`'s Shed Terminal unlock is still open (last call under [`TERMINAL_IDLE`] ago).
    #[must_use]
    pub fn terminal_open(&self, device: &str, now: u64) -> bool {
        let unlocks = self.unlocks.lock().unwrap_or_else(PoisonError::into_inner);
        unlocks
            .get(device)
            .is_some_and(|&at| at.saturating_add(TERMINAL_IDLE) > now)
    }

    /// Whether `device`'s Shed Terminal unlock is open; if so, refreshes its idle deadline to `now`.
    #[must_use]
    pub fn touch_terminal(&self, device: &str, now: u64) -> bool {
        let mut unlocks = self.unlocks.lock().unwrap_or_else(PoisonError::into_inner);
        match unlocks.get_mut(device) {
            Some(at) if at.saturating_add(TERMINAL_IDLE) > now => {
                *at = now;
                true
            }
            Some(_) => {
                unlocks.remove(device);
                false
            }
            None => false,
        }
    }

    /// Drops `device`'s Shed Terminal unlock immediately.
    pub fn lock_terminal(&self, device: &str) {
        self.unlocks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(device);
    }
}
