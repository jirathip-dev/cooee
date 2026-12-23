use std::fmt::Write as _;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::HttpsUrl;

/// A PKCE pair (S256) made from `random` bytes: the verifier, kept, and its challenge, sent.
#[must_use]
pub(crate) fn pkce(random: &[u8]) -> (String, String) {
    let verifier = B64.encode(random);
    let challenge = challenge(&verifier);
    (verifier, challenge)
}

/// The S256 challenge of `verifier`.
#[must_use]
pub fn challenge(verifier: &str) -> String {
    B64.encode(Sha256::digest(verifier.as_bytes()))
}

/// `v`, percent-encoded but for letters, digits and `-._~`.
#[must_use]
pub fn encode(v: &str) -> String {
    v.bytes().fold(String::new(), |mut s, b| {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            s.push(char::from(b));
        } else {
            write!(s, "%{b:02X}").ok();
        }
        s
    })
}

/// `pairs`, percent-encoded as a form or a query.
#[must_use]
pub fn form(pairs: &[(&str, &str)]) -> String {
    let pairs: Vec<String> = pairs
        .iter()
        .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
        .collect();
    pairs.join("&")
}

fn well_known(url: &str, doc: &str) -> [String; 2] {
    let rest = url.split_once("://").map_or("", |(_, r)| r);
    let at = rest.find('/').unwrap_or(rest.len());
    let origin = url.get(..url.len() - rest.len() + at).unwrap_or(url);
    let path = rest.get(at..).unwrap_or_default().trim_end_matches('/');
    [
        format!("{origin}/.well-known/{doc}{path}"),
        format!("{origin}/.well-known/{doc}"),
    ]
}

/// Where `url`'s protected-resource metadata may be, in the order to try (RFC 9728).
#[must_use]
pub(crate) fn resource_metadata(url: &HttpsUrl) -> [String; 2] {
    well_known(url.as_str(), "oauth-protected-resource")
}

/// The sign-in server a resource's metadata `doc` names first.
pub(crate) fn issuer_of(doc: &Value) -> Result<HttpsUrl, String> {
    let first = doc
        .get("authorization_servers")
        .and_then(|v| v.get(0))
        .and_then(Value::as_str);
    HttpsUrl::try_from(first.unwrap_or_default().to_owned())
        .map_err(|e| format!("the server names no sign-in server: {e}"))
}

/// Where `issuer`'s metadata may be, in the order to try (RFC 8414, then `OpenID`'s).
#[must_use]
pub(crate) fn issuer_metadata(issuer: &HttpsUrl) -> [String; 2] {
    let [oauth, _] = well_known(issuer.as_str(), "oauth-authorization-server");
    let open = format!(
        "{}/.well-known/openid-configuration",
        issuer.as_str().trim_end_matches('/')
    );
    [oauth, open]
}

/// A sign-in server's endpoints, from its metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// Where the owner signs in.
    pub authorize: HttpsUrl,
    /// Where a code or a refresh token is exchanged.
    pub token: HttpsUrl,
    /// Where a client registers itself, if it may.
    pub register: Option<HttpsUrl>,
    /// Where a token is revoked, if it can be.
    pub revoke: Option<HttpsUrl>,
}

impl Endpoints {
    /// Reads `issuer`'s metadata `doc`.
    pub fn read(issuer: &HttpsUrl, doc: &Value) -> Result<Self, String> {
        let trim = |s: &str| s.trim_end_matches('/').to_owned();
        if doc.get("issuer").and_then(Value::as_str).map(trim) != Some(trim(issuer.as_str())) {
            return Err(format!("the metadata isn't {}'s", issuer.as_str()));
        }
        let url = |k: &str| match doc.get(k).and_then(Value::as_str) {
            Some(u) => HttpsUrl::try_from(u.to_owned()).map(Some),
            None => Ok(None),
        };
        let need = |k: &str| url(k)?.ok_or_else(|| format!("the sign-in server has no {k}"));
        Ok(Self {
            authorize: need("authorization_endpoint")?,
            token: need("token_endpoint")?,
            register: url("registration_endpoint")?,
            revoke: url("revocation_endpoint")?,
        })
    }
}

/// What the owner opens to sign in: `authorize` asked for a code for `client` at `redirect`, with the PKCE `challenge`, `state`, `scopes` and the MCP server's `resource` (none when empty).
#[must_use]
pub(crate) fn authorize_url(
    authorize: &HttpsUrl,
    (client, redirect): (&str, &str),
    (state, challenge): (&str, &str),
    scopes: &[String],
    resource: &str,
) -> String {
    let scope = scopes.join(" ");
    let mut pairs = vec![
        ("response_type", "code"),
        ("client_id", client),
        ("redirect_uri", redirect),
        ("state", state),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
    ];
    if !resource.is_empty() {
        pairs.push(("resource", resource));
    }
    if !scope.is_empty() {
        pairs.push(("scope", &scope));
    }
    let join = if authorize.as_str().contains('?') {
        '&'
    } else {
        '?'
    };
    format!("{}{join}{}", authorize.as_str(), form(&pairs))
}
