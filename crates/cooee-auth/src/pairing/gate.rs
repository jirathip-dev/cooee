use std::net::IpAddr;

use super::{COOKIE, Headers};
use crate::{Device, Devices, Peek};

pub(crate) const PAIR: [&str; 2] = ["/screens/pair", "/screens/pair/action"];

/// The calls that need no paired device.
pub const OPEN: [&str; 7] = [
    "/connectors/callback",
    "/pair",
    "/pair/request",
    "/pair/claim",
    "/pair/cancel",
    "/passkey/challenge",
    "/passkey/signin",
];

/// The names this cooee answers to: loopback, its bind address (when not every address) and the allowed hosts.
#[must_use]
pub fn names(bind: IpAddr, allowed_hosts: &[String]) -> Vec<String> {
    let mut names: Vec<String> = ["localhost", "127.0.0.1", "[::1]"]
        .map(str::to_owned)
        .into();
    if !bind.is_unspecified() {
        names.push(match bind {
            IpAddr::V4(ip) => ip.to_string(),
            IpAddr::V6(ip) => format!("[{ip}]"),
        });
    }
    names.extend(allowed_hosts.iter().cloned());
    names
}

/// Whether `host` (with any port) is one of `names`, ignoring case.
#[must_use]
pub fn ours(names: &[String], host: &str) -> bool {
    let name = if host.starts_with('[') {
        host.split_inclusive(']').next().unwrap_or(host)
    } else {
        host.split(':').next().unwrap_or(host)
    };
    names.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// What the gate does with a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pass {
    Open,
    Paired(Device),
    Unpaired,
    Asking(String),
    Refused(u16, &'static str),
}

/// Lets request `h` for `path` (`uri_host`: the request line's host) through, or refuses it.
pub fn pass(
    (names, devices): (&[String], &Devices),
    h: &Headers<'_>,
    (path, uri_host): (&str, Option<&str>),
    now: u64,
) -> Pass {
    let host = h.host.or(uri_host);
    let origin = h.origin.map(|o| {
        o.strip_prefix("https://")
            .or_else(|| o.strip_prefix("http://"))
            .is_some_and(|o| ours(names, o))
    });
    if !host.is_some_and(|h| ours(names, h)) || origin == Some(false) {
        return Pass::Refused(403, "forbidden: foreign Host or Origin");
    }
    let open = OPEN.contains(&path) || path.starts_with("/mcp/agent/");
    let found = match h.jar(COOKIE).map(|t| devices.find(t, now)).transpose() {
        Ok(found) => found.flatten(),
        Err(_) if open => None,
        Err(e) => {
            crate::note!("cooee: devices: {e}");
            return Pass::Refused(503, "cooee can't read its paired devices: try again soon.");
        }
    };
    match found {
        Some(d) if open => Pass::Paired(d),
        None if open => Pass::Open,
        Some(d) => Pass::Paired(d),
        None if PAIR.contains(&path) => Pass::Unpaired,
        None if path == "/stream" || path.starts_with("/stream/") => asking(devices, h, now),
        None => Pass::Refused(
            401,
            "pair this device first: run `cooee pair` on the machine",
        ),
    }
}

fn asking(devices: &Devices, h: &Headers<'_>, now: u64) -> Pass {
    let open = h.claim().filter(|claim| match devices.peek(claim, now) {
        Ok(Peek::Gone) => false,
        Ok(_) => true,
        Err(e) => {
            crate::note!("cooee: devices: {e}");
            false
        }
    });
    open.map_or(Pass::Refused(401, "pair this device first"), Pass::Asking)
}
