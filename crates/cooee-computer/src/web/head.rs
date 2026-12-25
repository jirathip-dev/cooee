const DROPPED: [&str; 4] = [
    "connection",
    "proxy-connection",
    "proxy-authorization",
    "keep-alive",
];

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Asked {
    pub(super) host: String,
    pub(super) port: u16,
    pub(super) first: Option<Vec<u8>>,
}

pub(super) fn read(head: &[u8]) -> Option<Asked> {
    let mut lines = std::str::from_utf8(head).ok()?.split("\r\n");
    let words: Vec<&str> = lines.next()?.split(' ').collect();
    let &[method, target, version] = words.as_slice() else {
        return None;
    };
    if !version.starts_with("HTTP/1.") {
        return None;
    }
    if method == "CONNECT" {
        let (host, port) = place(target, None)?;
        return Some(Asked {
            host,
            port,
            first: None,
        });
    }
    let whole = target.strip_prefix("http://")?;
    let (at, path) = whole.split_at(whole.find(['/', '?']).unwrap_or(whole.len()));
    let (host, port) = place(at, Some(80))?;
    let slash = if path.starts_with('/') { "" } else { "/" };
    let mut first = format!("{method} {slash}{path} {version}\r\n");
    for line in lines.filter(|l| !l.is_empty() && !dropped(l)) {
        first.push_str(line);
        first.push_str("\r\n");
    }
    first.push_str("connection: close\r\n\r\n");
    Some(Asked {
        host,
        port,
        first: Some(first.into_bytes()),
    })
}

fn dropped(line: &str) -> bool {
    let name = line.split(':').next().unwrap_or(line).trim();
    DROPPED.iter().any(|d| name.eq_ignore_ascii_case(d))
}

fn place(at: &str, default: Option<u16>) -> Option<(String, u16)> {
    let (host, port) = match at.rsplit_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (at, default?),
    };
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_');
    (!host.is_empty() && host.bytes().all(plain)).then(|| (host.to_owned(), port))
}
