//! HMAC-SHA256 `X-Signature-256` signing and constant-time verification.

use hkdf::hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use super::AlertError;

fn nibble(n: u8) -> char {
    char::from(if n < 10 { b'0' + n } else { b'a' + (n - 10) })
}

/// Computes an `X-Signature-256` header value (`sha256=<hex HMAC-SHA256>`).
#[must_use]
pub fn sign(secret: &[u8], body: &[u8]) -> String {
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret) else {
        return String::new();
    };
    mac.update(body);
    let mut hex = String::with_capacity(64);
    for b in mac.finalize().into_bytes() {
        hex.push(nibble(b >> 4));
        hex.push(nibble(b & 0x0f));
    }
    format!("sha256={hex}")
}

/// Verifies `X-Signature-256` (`sha256=<hex>`) in constant time against `body` and `secret`.
pub fn verify(signature: &str, body: &[u8], secret: &[u8]) -> Result<(), AlertError> {
    let sig = signature
        .strip_prefix("sha256=")
        .and_then(unhex)
        .ok_or(AlertError::BadSignature)?;
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).map_err(|_| AlertError::BadSignature)?;
    mac.update(body);
    mac.verify_slice(&sig).map_err(|_| AlertError::BadSignature)
}

fn unhex(h: &str) -> Option<Vec<u8>> {
    let (pairs, rem) = h.as_bytes().as_chunks::<2>();
    if !rem.is_empty() {
        return None;
    }
    pairs
        .iter()
        .map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok())
        .collect()
}
