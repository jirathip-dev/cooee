//! Pairing's payloads: the code a device pairs with and the passkey ceremonies' answers.

use serde::{Deserialize, Serialize};

/// The paired device's cookie.
pub const COOKIE: &str = "cooee";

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

/// What `cooee pair` and the phone's Pair sheet show: the code, the link a QR code carries, its SVG and the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Code {
    /// The six digits.
    pub code: String,
    /// `<origin>/pair?code=<code>`.
    pub link: String,
    /// The link's QR code, as SVG (empty if it can't be drawn).
    pub svg: String,
    /// The host it pairs with, without its port.
    pub host: String,
}
