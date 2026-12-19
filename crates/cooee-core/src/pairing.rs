//! Pairing a new device, without HTTP: the request facts it reads, its cookies, a typed code's tries (five wrong a
//! minute refuse that address), the QR link, the passkey ceremonies (ES256, Face ID or a passcode) and the gate that
//! lets only paired devices (or the pairing calls) in.

use std::{
    collections::HashMap,
    io,
    sync::{Mutex, PoisonError},
};

use crate::{Devices, label};

mod gate;
mod passkey;
#[cfg(test)]
mod tests;

pub use gate::{OPEN, PAIR, Pass, names, ours, pass};
pub use passkey::{Assertion, NewPasskey, b64, signed, spki_point};

/// How long a passkey challenge holds, in milliseconds.
pub const CHALLENGE_TTL: u64 = 5 * 60 * 1000;

/// Wrong codes an address may try in a minute.
pub const TRIES: usize = 5;

/// The paired device's cookie.
pub const COOKIE: &str = "cooee";

/// The cookie a new device's request is collected with.
pub const CLAIM: &str = "cooee_claim";

/// What pairing reads of a request: its headers, each absent when not sent.
#[derive(Debug, Clone, Copy, Default)]
pub struct Headers<'a> {
    /// `Host`.
    pub host: Option<&'a str>,
    /// `Origin`.
    pub origin: Option<&'a str>,
    /// `X-Forwarded-For` (Tailscale serve's).
    pub forwarded: Option<&'a str>,
    /// `Cooee-Device`: the kind a native app sends (`Mac`).
    pub device: Option<&'a str>,
    /// `User-Agent`.
    pub agent: Option<&'a str>,
    /// `Cookie`.
    pub cookie: Option<&'a str>,
}

impl Headers<'_> {
    /// The `Host`, or empty.
    #[must_use]
    pub fn host(&self) -> &str {
        self.host.unwrap_or_default()
    }

    /// Who is asking, as the tries are counted: the last forwarded address, else `local`.
    #[must_use]
    pub fn client(&self) -> String {
        self.forwarded
            .and_then(|f| f.rsplit(',').next())
            .map_or("local", str::trim)
            .to_owned()
    }

    /// What the device is: the kind a native app sends when it is one, else the browser's user agent.
    #[must_use]
    pub fn agent(&self) -> String {
        self.device
            .filter(|kind| label(kind) == *kind)
            .or(self.agent)
            .unwrap_or_default()
            .to_owned()
    }

    /// Cookie `name`'s value.
    #[must_use]
    pub fn jar(&self, name: &str) -> Option<&str> {
        self.cookie?
            .split(';')
            .find_map(|c| c.trim().strip_prefix(name)?.strip_prefix('='))
    }

    /// The new device's claim, from its cookie.
    #[must_use]
    pub fn claim(&self) -> Option<String> {
        self.jar(CLAIM).filter(|c| !c.is_empty()).map(str::to_owned)
    }

    fn set(&self, name: &str, value: &str, age: u32) -> String {
        let secure = self.origin.is_some_and(|o| o.starts_with("https://"));
        format!(
            "{name}={value}; Path=/; Max-Age={age}; HttpOnly; SameSite=Strict{}",
            if secure { "; Secure" } else { "" }
        )
    }

    /// The `Set-Cookie` that pairs this device with `token`, for a year.
    #[must_use]
    pub fn cookie(&self, token: &str) -> String {
        self.set(COOKIE, token, 31_536_000)
    }

    /// The `Set-Cookie` holding a request's `claim` for 5 minutes, or clearing it.
    #[must_use]
    pub fn claim_cookie(&self, claim: Option<&str>) -> String {
        let (claim, age) = claim.map_or(("", 0), |c| (c, 300));
        self.set(CLAIM, claim, age)
    }
}

/// The relying party a passkey is for: the host without its port.
#[must_use]
pub fn rp_id(host: &str) -> &str {
    host.split(':').next().unwrap_or(host)
}

/// A code typed into its six boxes (or one), digits only.
#[must_use]
pub fn digits(boxes: &[&str]) -> String {
    boxes
        .iter()
        .flat_map(|d| d.chars().filter(char::is_ascii_digit))
        .collect()
}

/// What a typed code did: paired (the token), wrong (tries left), no code open, or too many tries (seconds to wait).
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(missing_docs, reason = "the enum's line names each variant")]
pub enum Tried {
    Paired(String),
    Wrong { left: usize },
    Expired,
    Limited { wait: u64 },
}

/// The server's pairing state between requests: each address's recent wrong codes and the open passkey challenges.
#[derive(Debug, Default)]
pub struct Pairing {
    misses: Mutex<HashMap<String, Vec<u64>>>,
    challenges: Mutex<Vec<(String, u64)>>,
}

impl Pairing {
    fn limited(&self, who: &str, now: u64) -> Option<u64> {
        let mut misses = self.misses.lock().unwrap_or_else(PoisonError::into_inner);
        misses.retain(|_, m| {
            m.retain(|at| at + 60_000 > now);
            !m.is_empty()
        });
        let mine = misses.get(who).map_or(&[][..], Vec::as_slice);
        (mine.len() >= TRIES)
            .then(|| {
                mine.first()
                    .map(|first| (first + 60_000 - now).div_ceil(1000))
            })
            .flatten()
    }

    /// Tries `code` from the request `h` at `now`: it pairs once, and five wrong ones a minute refuse that address.
    pub fn try_code(
        &self,
        devices: &Devices,
        h: &Headers<'_>,
        code: &str,
        now: u64,
    ) -> io::Result<Tried> {
        let who = h.client();
        if let Some(wait) = self.limited(&who, now) {
            return Ok(Tried::Limited { wait });
        }
        let open = devices.code_open(now)?;
        if let Some(token) = devices.claim(code, &h.agent(), now)? {
            return Ok(Tried::Paired(token));
        }
        if !open {
            return Ok(Tried::Expired);
        }
        let left = {
            let mut misses = self.misses.lock().unwrap_or_else(PoisonError::into_inner);
            let mine = misses.entry(who).or_default();
            mine.push(now);
            TRIES.saturating_sub(mine.len())
        };
        Ok(if left == 0 {
            Tried::Limited { wait: 60 }
        } else {
            Tried::Wrong { left }
        })
    }
}

/// What `cooee pair` and the phone's Pair sheet show: the code, the link a QR code carries, its SVG and the host.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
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

impl Code {
    /// Opens a new code in `devices` and the link to it from the request `h`'s origin (else `https://<host>`).
    pub fn open(devices: &Devices, h: &Headers<'_>, now: u64) -> io::Result<Self> {
        let code = devices.pair(now)?;
        let base = h
            .origin
            .map_or_else(|| format!("https://{}", h.host()), str::to_owned);
        let link = format!("{base}/pair?code={code}");
        let svg = qrcode::QrCode::new(&link).map(|q| {
            q.render::<qrcode::render::svg::Color>()
                .min_dimensions(200, 200)
                .build()
        });
        Ok(Self {
            code,
            link,
            svg: svg.unwrap_or_default(),
            host: rp_id(h.host()).to_owned(),
        })
    }
}
