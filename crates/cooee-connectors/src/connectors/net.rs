use std::sync::{
    OnceLock,
    atomic::{AtomicU16, Ordering},
};

use serde_json::Value;

/// A whole answer: its status and body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// The HTTP status.
    pub status: u16,
    /// The body, as text.
    pub body: String,
}

impl Reply {
    /// Whether it is a 2xx.
    #[must_use]
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Its body as JSON (null when it isn't).
    #[must_use]
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_default()
    }
}

/// Ends a [`Stream`] from any thread: its lines stop and what it holds is let go.
pub type Stop = Box<dyn Fn() + Send + Sync>;

/// A streamed answer: its status, its header lines, then its body a line at a time (no `\r`).
pub struct Stream {
    /// The HTTP status.
    pub status: u16,
    /// Its header lines, `Name: value`, the status line first.
    pub head: Vec<String>,
    /// Its body's lines, as they arrive.
    pub lines: Box<dyn Iterator<Item = String> + Send>,
    /// Ends it, also while a line is waited for.
    pub stop: Stop,
}

impl Stream {
    /// Header `name`'s value (any case).
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.head.iter().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim())
        })
    }
}

impl Iterator for Stream {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        self.lines.next()
    }
}

/// How the connectors reach the web: the server supplies one (curl, no redirect followed); a test, a fake.
pub trait Net: Send + Sync {
    fn fetch(
        &self,
        method: &str,
        url: &str,
        headers: &[String],
        body: Option<&[u8]>,
    ) -> Result<Reply, String>;

    fn stream(
        &self,
        method: &str,
        url: &str,
        headers: &[String],
        body: Option<&[u8]>,
    ) -> Result<Stream, String>;
}

pub(super) struct Watched<'a> {
    net: &'a dyn Net,
    still: &'a dyn Fn() -> Result<(), String>,
    refused: OnceLock<String>,
    status: AtomicU16,
}

impl<'a> Watched<'a> {
    pub(super) fn new(net: &'a dyn Net, still: &'a dyn Fn() -> Result<(), String>) -> Self {
        Self {
            net,
            still,
            refused: OnceLock::new(),
            status: AtomicU16::new(0),
        }
    }

    pub(super) fn status(&self) -> u16 {
        self.status.load(Ordering::Relaxed)
    }

    pub(super) fn refused(&self) -> Option<&String> {
        self.refused.get()
    }

    fn checked(&self) -> Result<&dyn Net, String> {
        if let Some(why) = self.refused.get() {
            return Err(why.clone());
        }
        (self.still)().inspect_err(|why| {
            self.refused.set(why.clone()).ok();
        })?;
        self.note(0);
        Ok(self.net)
    }

    fn note(&self, status: u16) {
        self.status.store(status, Ordering::Relaxed);
    }

    pub(super) fn fetch(
        &self,
        method: &str,
        url: &str,
        headers: &[String],
        body: Option<&[u8]>,
    ) -> Result<Reply, String> {
        self.checked()?
            .fetch(method, url, headers, body)
            .inspect(|r| self.note(r.status))
    }

    pub(super) fn stream(
        &self,
        method: &str,
        url: &str,
        headers: &[String],
        body: Option<&[u8]>,
    ) -> Result<Stream, String> {
        self.checked()?
            .stream(method, url, headers, body)
            .inspect(|s| self.note(s.status))
    }
}
