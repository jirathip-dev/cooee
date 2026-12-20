use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as B64},
};
use p256::{
    SecretKey,
    ecdsa::{Signature, SigningKey, signature::Signer},
};

/// The APNs provider JWT: key `key_id` of team `team_id`, issued at `now`.
#[must_use]
pub(crate) fn apns_jwt(k: &SecretKey, key_id: &str, team_id: &str, now: u64) -> String {
    let header = serde_json::json!({"alg": "ES256", "kid": key_id});
    let claims = serde_json::json!({"iss": team_id, "iat": now});
    let msg = format!(
        "{}.{}",
        B64.encode(header.to_string()),
        B64.encode(claims.to_string())
    );
    let sig: Signature = SigningKey::from(k).sign(msg.as_bytes());
    format!("{msg}.{}", B64.encode(sig.to_bytes()))
}

pub(super) fn p8_key(pem: &str) -> Option<SecretKey> {
    let b64: String = pem.lines().filter(|l| !l.starts_with("-----")).collect();
    let der = STANDARD.decode(b64.trim()).ok()?;
    let at = der.windows(5).position(|w| w == [2, 1, 1, 4, 32])? + 5;
    SecretKey::from_slice(der.get(at..at + 32)?).ok()
}

#[cfg(test)]
pub(super) mod tests {
    use p256::{SecretKey, elliptic_curve::sec1::ToSec1Point};

    pub(in crate::push) fn new_key() -> SecretKey {
        loop {
            if let Ok(k) = SecretKey::from_slice(&cooee_core::random(32).unwrap()) {
                return k;
            }
        }
    }

    pub(in crate::push) fn public(k: &SecretKey) -> Vec<u8> {
        k.public_key().to_sec1_point(false).as_bytes().to_vec()
    }
}
