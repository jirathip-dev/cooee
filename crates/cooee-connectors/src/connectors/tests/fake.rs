use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use crate::{
    connectors::{Clock, Connectors, Net, Reply, Stream, Vault},
    mcp::Server,
};

#[derive(Debug, Clone)]
pub(super) struct Seen {
    pub(super) method: String,
    pub(super) url: String,
    pub(super) headers: Vec<String>,
    pub(super) body: String,
}

pub(super) type Answer = (u16, Vec<String>, String);

type Answers = Box<dyn Fn(&Seen) -> Answer + Send + Sync>;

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
            stop: Box::new(|| {}),
        })
    }
}

#[derive(Default)]
struct Readers {
    open: Mutex<usize>,
    changed: Condvar,
}

struct Read<I> {
    lines: I,
    readers: Arc<Readers>,
}

impl<I> Read<I> {
    fn new(lines: I, readers: &Arc<Readers>) -> Self {
        *readers.open.lock().unwrap() += 1;
        Self {
            lines,
            readers: Arc::clone(readers),
        }
    }
}

impl<I> Drop for Read<I> {
    fn drop(&mut self) {
        *self.readers.open.lock().unwrap() -= 1;
        self.readers.changed.notify_all();
    }
}

impl<I: Iterator> Iterator for Read<I> {
    type Item = I::Item;

    fn next(&mut self) -> Option<I::Item> {
        self.lines.next()
    }
}

type Open = Arc<Mutex<Option<mpsc::Sender<String>>>>;

pub(super) struct Live {
    web: Arc<Web>,
    open: Mutex<Open>,
    readers: Arc<Readers>,
    pub(super) keeps: AtomicBool,
}

impl Live {
    pub(super) fn new(web: &Arc<Web>) -> Self {
        Self {
            web: Arc::clone(web),
            open: Mutex::default(),
            readers: Arc::default(),
            keeps: AtomicBool::new(false),
        }
    }

    pub(super) fn reads(&self, streams: usize) {
        let open = self.readers.open.lock().unwrap();
        let (changed, most) = (&self.readers.changed, Duration::from_secs(5));
        let (open, _) = changed
            .wait_timeout_while(open, most, |open| *open != streams)
            .unwrap();
        assert_eq!(*open, streams, "streams still read");
    }
}

impl Net for Live {
    fn fetch(
        &self,
        method: &str,
        url: &str,
        headers: &[String],
        body: Option<&[u8]>,
    ) -> Result<Reply, String> {
        let open = Arc::clone(&self.open.lock().unwrap());
        let r = self.web.fetch(method, url, headers, body)?;
        let mut open = open.lock().unwrap();
        if url.ends_with("/messages") && r.status == 401 {
            open.take_if(|_| !self.keeps.load(Ordering::SeqCst));
        } else if url.ends_with("/messages") && r.ok() && asks(body) {
            let tx = open.as_ref().unwrap();
            tx.send(format!("data: {}", r.body)).unwrap();
        }
        Ok(r)
    }

    fn stream(
        &self,
        method: &str,
        url: &str,
        headers: &[String],
        body: Option<&[u8]>,
    ) -> Result<Stream, String> {
        let mut s = self.web.stream(method, url, headers, body)?;
        if url.ends_with("/sse") && s.status == 200 {
            let (tx, rx) = mpsc::channel();
            let open: Open = Arc::new(Mutex::new(Some(tx)));
            *self.open.lock().unwrap() = Arc::clone(&open);
            let lines = s.lines.chain(rx);
            s.lines = Box::new(Read::new(lines, &self.readers));
            s.stop = Box::new(move || drop(open.lock().unwrap().take()));
        }
        Ok(s)
    }
}

fn asks(body: Option<&[u8]>) -> bool {
    let msg: serde_json::Value = serde_json::from_slice(body.unwrap_or_default()).unwrap();
    msg.get("id").is_some()
}

fn at(data: &Path, name: &str) -> PathBuf {
    data.join("vault").join(name)
}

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

pub(super) fn pairs(s: &str) -> HashMap<String, String> {
    s.split('&')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect()
}

pub(super) fn bearer(
    c: &Connectors,
    s: &Server,
    now: Clock<'_>,
) -> Result<(String, String), String> {
    let sign_in = c.sign_in(&s.name, "main")?.unwrap_or_default();
    c.credential(s, ("main", &sign_in), now, None)
        .map(|(b, _)| b)
}

pub(super) fn json(status: u16, v: &serde_json::Value) -> Answer {
    (
        status,
        vec!["Content-Type: application/json".to_owned()],
        v.to_string(),
    )
}
