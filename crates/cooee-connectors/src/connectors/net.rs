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

/// A streamed answer: its status, its header lines, then its body a line at a time (no `\r`).
pub struct Stream {
    /// The HTTP status.
    pub status: u16,
    /// Its header lines, `Name: value`, the status line first.
    pub head: Vec<String>,
    /// Its body's lines, as they arrive.
    pub lines: Box<dyn Iterator<Item = String> + Send>,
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
    /// `method` on `url` with `headers` (`Name: value`) and `body`: the whole answer.
    fn fetch(
        &self,
        method: &str,
        url: &str,
        headers: &[String],
        body: Option<&[u8]>,
    ) -> Result<Reply, String>;

    /// As [`Net::fetch`], the answer streamed.
    fn stream(
        &self,
        method: &str,
        url: &str,
        headers: &[String],
        body: Option<&[u8]>,
    ) -> Result<Stream, String>;
}
