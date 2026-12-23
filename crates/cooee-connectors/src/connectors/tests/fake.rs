use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use crate::connectors::{Net, Reply, Stream, Vault};

/// One request the fake saw.
#[derive(Debug, Clone)]
pub(super) struct Seen {
    pub(super) method: String,
    pub(super) url: String,
    pub(super) headers: Vec<String>,
    pub(super) body: String,
}

/// What the fake answers: status, header lines (no status line) and body.
pub(super) type Answer = (u16, Vec<String>, String);

type Answers = Box<dyn Fn(&Seen) -> Answer + Send + Sync>;

/// A web of one closure: it answers each request and keeps it.
pub(super) struct Web {
    answer: Answers,
    pub(super) seen: Mutex<Vec<Seen>>,
}

impl Web {
    pub(super) fn new(answer: impl Fn(&Seen) -> Answer + Send + Sync + 'static) -> Self {
        Self {
            answer: Box::new(answer),
            seen: Mutex::default(),
        }
    }

    fn take(&self, method: &str, url: &str, headers: &[String], body: Option<&[u8]>) -> Answer {
        let seen = Seen {
            method: method.to_owned(),
            url: url.to_owned(),
            headers: headers.to_vec(),
            body: body.map_or_else(String::new, |b| String::from_utf8_lossy(b).into_owned()),
        };
        let got = (self.answer)(&seen);
        self.seen.lock().unwrap().push(seen);
        got
    }

    pub(super) fn lines(&self) -> Vec<String> {
        let seen = self.seen.lock().unwrap();
        seen.iter()
            .map(|s| format!("{} {}", s.method, s.url))
            .collect()
    }
}

impl Net for Web {
    fn fetch(
        &self,
        method: &str,
        url: &str,
        headers: &[String],
        body: Option<&[u8]>,
    ) -> Result<Reply, String> {
        let (status, _, body) = self.take(method, url, headers, body);
        Ok(Reply { status, body })
    }

    fn stream(
        &self,
        method: &str,
        url: &str,
        headers: &[String],
        body: Option<&[u8]>,
    ) -> Result<Stream, String> {
        let (status, mut head, body) = self.take(method, url, headers, body);
        head.insert(0, format!("HTTP/1.1 {status} X"));
        let lines: Vec<String> = body.lines().map(str::to_owned).collect();
        Ok(Stream {
            status,
            head,
            lines: Box::new(lines.into_iter()),
        })
    }
}

fn at(data: &Path, name: &str) -> PathBuf {
    data.join("vault").join(name)
}

/// A vault of plain files under `data/vault`, so a test never touches the keychain.
pub(super) const FILES: Vault = Vault {
    get: |data, name| match fs::read_to_string(at(data, name)) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    },
    set: |data, name, value| {
        fs::create_dir_all(data.join("vault"))?;
        fs::write(at(data, name), value)
    },
    remove: |data, name| match fs::remove_file(at(data, name)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    },
};

pub(super) fn item(data: &Path, name: &str) -> PathBuf {
    at(data, name)
}

fn decode(s: &str) -> String {
    let mut out = Vec::new();
    let mut b = s.bytes();
    while let Some(c) = b.next() {
        match c {
            b'%' => {
                let h: String = [b.next().unwrap(), b.next().unwrap()]
                    .iter()
                    .map(|&c| char::from(c))
                    .collect();
                out.push(u8::from_str_radix(&h, 16).unwrap());
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
    }
    String::from_utf8(out).unwrap()
}

/// A form's or query's pairs, decoded.
pub(super) fn pairs(s: &str) -> HashMap<String, String> {
    s.split('&')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect()
}

pub(super) fn json(status: u16, v: &serde_json::Value) -> Answer {
    (
        status,
        vec!["Content-Type: application/json".to_owned()],
        v.to_string(),
    )
}
