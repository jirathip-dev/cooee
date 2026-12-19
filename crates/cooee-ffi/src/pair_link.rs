//! What the owner typed or scanned to pair (port of the legacy `PairTarget`): an address, or the link `cooee pair`
//! prints (`https://mac.tailnet.example:4747/pair?code=730518`). The link isn't a server URL: [`pair_target`]
//! splits it into the server (scheme, host and port only, what [`crate::client::CooeeClient::new`] takes) and the
//! code to pair with.

/// A server to pair with and, from a link, its code.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PairTarget {
    /// `scheme://host[:port]`, no path, query or fragment.
    pub url: String,
    /// The link's `code`, if it had one.
    pub code: Option<String>,
}

/// `typed` as a server and code (`https://` when no scheme is given); `None` when it names no host.
#[allow(
    clippy::needless_pass_by_value,
    reason = "UniFFI hands an exported function owned values"
)]
#[uniffi::export]
#[must_use]
pub fn pair_target(typed: String) -> Option<PairTarget> {
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    let full = if typed.contains("://") {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    };
    let parsed = reqwest::Url::parse(&full).ok()?;
    let host = parsed.host_str().filter(|h| !h.is_empty())?;
    let port = parsed.port().map_or_else(String::new, |p| format!(":{p}"));
    let code = parsed
        .query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, v)| v.into_owned());
    Some(PairTarget {
        url: format!("{}://{host}{port}", parsed.scheme()),
        code,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(typed: &str) -> Option<PairTarget> {
        pair_target(typed.to_owned())
    }

    #[test]
    fn a_typed_address_or_a_link_is_a_server() {
        let plain = target("host-a.local:4100").map(|t| t.url);
        assert_eq!(plain.as_deref(), Some("https://host-a.local:4100"));
        let link = target(" http://127.0.0.1:4100/pair?code=123456 ");
        let want = PairTarget {
            url: "http://127.0.0.1:4100".into(),
            code: Some("123456".into()),
        };
        assert_eq!(link, Some(want));
        assert_eq!(target("  "), None);
        assert_eq!(target("http://"), None);
    }

    #[test]
    fn the_link_cooee_pair_prints_is_a_url_the_client_takes() {
        let t = target("https://mac.tailnet.example:4747/pair?code=730518").unwrap();
        assert_eq!(t.code.as_deref(), Some("730518"));
        let server = crate::models::Server {
            url: t.url,
            token: None,
        };
        assert!(crate::client::CooeeClient::new(server, "Mac".into(), 0).is_ok());
    }
}
