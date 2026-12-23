//! The one error Swift catches: a server's refusal (with its own words when it sent `cooee-error: 1`), a transport
//! failure, a body that didn't decode, a pairing that set no token, a request this device couldn't make, a bad URL,
//! or the GPU.

/// Why a call failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    /// The server answered `status`; `text` is its own message, or empty when it wasn't cooee's (the legacy
    /// `APIError`).
    #[error("{}", if text.is_empty() { format!("The server answered {status}.") } else { text.clone() })]
    Http { status: u16, text: String },
    /// The request didn't get an answer (no route, refused, timed out, TLS).
    #[error("{why}")]
    Network { why: String, offline: bool },
    /// The answer wasn't the type it should be.
    #[error("{why}")]
    Decode { why: String },
    /// The server said this device paired but set no `cooee` cookie: its one-shot code (or claim) is spent, so only
    /// pairing again can help.
    #[error("{why}")]
    Unpaired { why: String },
    /// This device couldn't make the request at all (a token that isn't a valid header value, the bridge's runtime):
    /// the same call would fail the same way.
    #[error("{why}")]
    Local { why: String },
    /// The server URL or a path didn't parse.
    #[error("bad URL {url}")]
    BadUrl { url: String },
    /// The GPU couldn't draw (no adapter, no device, a validation error).
    #[error("{why}")]
    Birds { why: String },
}

impl FfiError {
    /// Whether retrying may help: a transport failure, an answer that didn't decode, or a `5xx` (the legacy stream
    /// gave up below 500).
    #[must_use]
    pub const fn retryable(&self) -> bool {
        match self {
            Self::Http { status, .. } => *status >= 500,
            Self::Network { .. } | Self::Decode { .. } => true,
            Self::Unpaired { .. }
            | Self::Local { .. }
            | Self::BadUrl { .. }
            | Self::Birds { .. } => false,
        }
    }
}

impl From<reqwest::Error> for FfiError {
    fn from(e: reqwest::Error) -> Self {
        // A request that never left (a bad header value) isn't the network's fault, and won't build next time either.
        if e.is_builder() {
            return Self::Local { why: e.to_string() };
        }
        Self::Network {
            offline: offline(&e),
            why: e.to_string(),
        }
    }
}

impl From<cooee_proto::api::CodecError> for FfiError {
    fn from(e: cooee_proto::api::CodecError) -> Self {
        Self::Decode { why: e.to_string() }
    }
}

impl From<cooee_birds::BirdsError> for FfiError {
    fn from(e: cooee_birds::BirdsError) -> Self {
        Self::Birds { why: e.to_string() }
    }
}

/// Whether `e` failed because this device has no network (the legacy `.notConnectedToInternet`), not because the
/// server is down.
fn offline(e: &(dyn std::error::Error + 'static)) -> bool {
    let mut source = Some(e);
    while let Some(err) = source {
        if let Some(io) = err.downcast_ref::<std::io::Error>() {
            return matches!(
                io.kind(),
                std::io::ErrorKind::NetworkUnreachable | std::io::ErrorKind::NetworkDown
            );
        }
        source = err.source();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_says_its_own_words_or_the_status() {
        let own = FfiError::Http {
            status: 403,
            text: "That code is wrong.".into(),
        };
        assert_eq!(own.to_string(), "That code is wrong.");
        let bare = FfiError::Http {
            status: 502,
            text: String::new(),
        };
        assert_eq!(bare.to_string(), "The server answered 502.");
        assert!(!own.retryable() && bare.retryable());
    }

    #[test]
    fn an_unreachable_network_is_offline_and_a_refusal_is_not() {
        let down = std::io::Error::from(std::io::ErrorKind::NetworkUnreachable);
        assert!(offline(&down));
        let refused = std::io::Error::from(std::io::ErrorKind::ConnectionRefused);
        assert!(!offline(&refused));
    }
}
