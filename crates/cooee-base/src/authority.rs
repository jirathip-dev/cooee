use std::net::Ipv6Addr;

/// This Mac's own names, as an authority spells them.
pub const LOOPBACK: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

/// The host of `authority` (`host`, `host:port`, `[v6]` or `[v6]:port`), an IPv6 one in its brackets; none when it holds anything else, as userinfo or a port that isn't a `u16`.
#[must_use]
pub fn host_of(authority: &str) -> Option<&str> {
    let end = if authority.starts_with('[') {
        authority.find(']')? + 1
    } else {
        authority.find(':').unwrap_or(authority.len())
    };
    let (host, rest) = authority.split_at_checked(end)?;
    let port = rest.is_empty() || rest.strip_prefix(':').is_some_and(is_port);
    (port && is_host(host)).then_some(host)
}

fn is_port(port: &str) -> bool {
    port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok()
}

fn is_host(host: &str) -> bool {
    if let Some(v6) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return v6.parse::<Ipv6Addr>().is_ok();
    }
    let part = |c: char| {
        c.is_ascii_alphanumeric()
            || matches!(c, '.' | '-' | '_')
            || !(c.is_ascii() || c.is_whitespace() || c.is_control())
    };
    !host.is_empty() && host.chars().all(part)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_authority_is_a_host_and_an_optional_port() {
        for (authority, host) in [
            ("localhost", "localhost"),
            ("mac.tail.example:65535", "mac.tail.example"),
            ("127.0.0.1:4747", "127.0.0.1"),
            ("[::1]", "[::1]"),
            ("[fd7a::1]:4747", "[fd7a::1]"),
            ("bücher.example", "bücher.example"),
        ] {
            assert_eq!(host_of(authority), Some(host), "{authority}");
        }
    }

    #[test]
    fn anything_else_in_an_authority_refuses_it() {
        for bad in [
            "",
            ":80",
            "localhost:",
            "localhost:+80",
            "localhost:65536",
            "localhost:80:80",
            "localhost:80@evil.example",
            "localhost@evil.example",
            "localhost:80/x",
            "localhost?x",
            "localhost#x",
            "localhost\\x",
            "localhost%2f",
            "local host",
            "localhost:80 ",
            "localhost\u{a0}",
            "::1",
            "[::1",
            "[]",
            "[localhost]",
            "[::1].evil.example",
            "[::1]:80@evil.example",
            "[::1]80",
        ] {
            assert_eq!(host_of(bad), None, "{bad}");
        }
    }
}
