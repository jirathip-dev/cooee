use std::{
    collections::HashMap,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    HttpsUrl, Transport, lock,
    net::{Stop, Stream, Watched},
};
use crate::mcp::error;

type Waiting = Arc<Mutex<Option<HashMap<String, mpsc::Sender<Value>>>>>;
type Answered = Result<Answer, String>;

pub(super) type How<'a> = (&'a [String], Duration);

#[derive(Default)]
struct Http {
    id: Option<String>,
    version: Option<String>,
}

struct Sse {
    endpoint: String,
    waiting: Waiting,
    stop: Stop,
}

enum Link {
    Http { url: String, state: Mutex<Http> },
    Sse(Sse),
}

pub(super) struct Session {
    link: Link,
}

pub(super) struct Answer {
    pub(super) status: u16,
    got: Vec<Value>,
    pub(super) lost: bool,
}

impl Answer {
    const fn new(status: u16, got: Vec<Value>) -> Self {
        Self {
            status,
            got,
            lost: false,
        }
    }

    fn result(&self, msg: &Value) -> Option<&Value> {
        let id = msg.get("id")?;
        let mut mine = self.got.iter().filter(|m| m.get("id") == Some(id));
        mine.find_map(|m| m.get("result"))
    }

    pub(super) fn welcomes(&self, step: &Value) -> Result<(), String> {
        if !ok(self.status) {
            return Err(said(self.status));
        }
        if self.result(step).is_some() {
            return Ok(());
        }
        if let Some(e) = self.got.iter().find_map(|m| m.get("error")) {
            let why = e.get("message").and_then(Value::as_str);
            return Err(why.unwrap_or("the server refused it").to_owned());
        }
        if step.get("id").is_some() {
            return Err("the server didn't answer the session's initialize".to_owned());
        }
        Ok(())
    }

    pub(super) fn into_messages(self, msg: &Value) -> Vec<Value> {
        if ok(self.status) {
            self.got
        } else {
            refused(msg, self.status)
        }
    }
}

fn origin(url: &str) -> &str {
    let after = url.find("://").map_or(0, |i| i + 3);
    let end = url
        .get(after..)
        .and_then(|r| r.find(['/', '?', '#']))
        .map_or(url.len(), |i| i + after);
    url.get(..end).unwrap_or(url)
}

fn answer_to(msg: &Value) -> Option<String> {
    let answer = msg.get("result").or_else(|| msg.get("error")).is_some();
    msg.get("id").filter(|_| answer).map(Value::to_string)
}

const fn ok(status: u16) -> bool {
    status >= 200 && status < 300
}

fn said(status: u16) -> String {
    format!("the server answered HTTP {status}")
}

fn refused(msg: &Value, status: u16) -> Vec<Value> {
    msg.get("id")
        .map(|id| error(id, -32000, &said(status)))
        .into_iter()
        .collect()
}

pub(super) fn starts(msg: &Value) -> bool {
    msg.get("method").and_then(Value::as_str) == Some("initialize")
}

pub(super) fn greets(msg: &Value) -> bool {
    starts(msg) || msg.get("method") == ready().get("method")
}

fn ready() -> Value {
    json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
}

fn greeting(hello: Value, msg: &Value) -> Vec<Value> {
    if starts(msg) {
        Vec::new()
    } else if greets(msg) {
        vec![hello]
    } else {
        vec![hello, ready()]
    }
}

fn data(l: &str) -> Option<Value> {
    l.strip_prefix("data:")
        .and_then(|d| serde_json::from_str(d).ok())
}

impl Session {
    pub(super) fn open(
        net: &Watched<'_>,
        (url, transport): (&HttpsUrl, Transport),
        headers: &[String],
    ) -> Result<Self, String> {
        let link = match transport {
            Transport::Http => Link::Http {
                url: url.as_str().to_owned(),
                state: Mutex::default(),
            },
            Transport::Sse => Link::Sse(Sse::open(net, url, headers)?),
        };
        Ok(Self { link })
    }

    pub(super) const fn streams(&self) -> bool {
        matches!(self.link, Link::Sse(_))
    }

    pub(super) fn greet(
        &self,
        hello: Value,
        net: &Watched<'_>,
        how: How<'_>,
        msg: &Value,
    ) -> Result<(), String> {
        for step in greeting(hello, msg) {
            self.send(net, how, &step)?.welcomes(&step)?;
        }
        Ok(())
    }

    pub(super) fn send(&self, net: &Watched<'_>, how: How<'_>, msg: &Value) -> Answered {
        let (url, state) = match &self.link {
            Link::Http { url, state } => (url, state),
            Link::Sse(sse) => return sse.send(net, how, msg),
        };
        let answer = Self::post(net, (url, state), how.0, msg)?;
        if starts(msg) && ok(answer.status) {
            let settled = answer.result(msg).and_then(|r| r.get("protocolVersion"));
            lock(state).version = settled.and_then(Value::as_str).map(str::to_owned);
        }
        Ok(answer)
    }

    fn post(
        net: &Watched<'_>,
        (url, h): (&str, &Mutex<Http>),
        headers: &[String],
        msg: &Value,
    ) -> Answered {
        let (id, version) = {
            let h = lock(h);
            (h.id.clone(), h.version.clone())
        };
        let mut all = vec![
            "Content-Type: application/json".to_owned(),
            "Accept: application/json, text/event-stream".to_owned(),
        ];
        let carried = id.is_some();
        all.extend(id.map(|s| format!("Mcp-Session-Id: {s}")));
        all.extend(version.map(|v| format!("MCP-Protocol-Version: {v}")));
        all.extend_from_slice(headers);
        let body = msg.to_string();
        let mut s = net.stream("POST", url, &all, Some(body.as_bytes()))?;
        if let Some(sid) = s.header("mcp-session-id") {
            lock(h).id = Some(sid.to_owned());
        }
        let events = s
            .header("content-type")
            .is_some_and(|t| t.starts_with("text/event-stream"));
        let status = s.status;
        let answer = |got| Answer {
            lost: carried && status == 404,
            ..Answer::new(status, got)
        };
        if !events {
            let text: String = s.by_ref().collect();
            let got = match serde_json::from_str(&text) {
                Ok(Value::Array(all)) => all,
                Ok(one) => vec![one],
                Err(_) => Vec::new(),
            };
            return Ok(answer(got));
        }
        let mine = msg.get("id").map(Value::to_string);
        let mut got = Vec::new();
        for l in s.by_ref() {
            let Some(m) = data(&l) else {
                continue;
            };
            let done = mine.is_some() && answer_to(&m) == mine;
            got.push(m);
            if done {
                break;
            }
        }
        Ok(answer(got))
    }
}

impl Drop for Sse {
    fn drop(&mut self) {
        (self.stop)();
    }
}

impl Sse {
    fn open(net: &Watched<'_>, url: &HttpsUrl, headers: &[String]) -> Result<Self, String> {
        let mut all = vec!["Accept: text/event-stream".to_owned()];
        all.extend_from_slice(headers);
        let mut s = net.stream("GET", url.as_str(), &all, None)?;
        if !ok(s.status) {
            return Err(format!("{}: HTTP {}", url.as_str(), s.status));
        }
        let mut named = s.by_ref().skip_while(|l| l != "event: endpoint");
        let at = named.find_map(|l| l.strip_prefix("data:").map(|d| d.trim().to_owned()));
        let at = at.ok_or("the sse server named no endpoint")?;
        let home = origin(url.as_str());
        let endpoint = if at.starts_with('/') {
            format!("{home}{at}")
        } else {
            at
        };
        if origin(&endpoint) != home {
            return Err(format!("the sse endpoint {endpoint} isn't on {home}"));
        }
        let Stream { lines, stop, .. } = s;
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        let w = Arc::clone(&waiting);
        std::thread::spawn(move || {
            for l in lines {
                if let Some((id, msg)) = data(&l).and_then(|m| Some((answer_to(&m)?, m)))
                    && let Some(tx) = lock(&w).as_mut().and_then(|w| w.remove(&id))
                {
                    tx.send(msg).ok();
                }
            }
            lock(&w).take();
        });
        Ok(Self {
            endpoint,
            waiting,
            stop,
        })
    }

    fn send(&self, net: &Watched<'_>, (headers, wait): How<'_>, msg: &Value) -> Answered {
        let waiting = &self.waiting;
        let closed = || "the sse stream closed".to_owned();
        let rx = match msg.get("id") {
            Some(id) => {
                let (tx, rx) = mpsc::channel();
                let mut w = lock(waiting);
                w.as_mut().ok_or_else(closed)?.insert(id.to_string(), tx);
                Some((id.to_string(), rx))
            }
            None => None,
        };
        let mut all = vec!["Content-Type: application/json".to_owned()];
        all.extend_from_slice(headers);
        let body = msg.to_string();
        let forget = |id: &str| lock(waiting).as_mut().map(|w| w.remove(id));
        let r = net.fetch("POST", &self.endpoint, &all, Some(body.as_bytes()));
        let Some((id, rx)) = rx else {
            return r.map(|r| Answer::new(r.status, Vec::new()));
        };
        let status = match r {
            Ok(r) if r.ok() => r.status,
            r => {
                forget(&id);
                return r.map(|r| Answer::new(r.status, Vec::new()));
            }
        };
        match rx.recv_timeout(wait) {
            Ok(a) => Ok(Answer::new(status, vec![a])),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(closed()),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                forget(&id);
                Err(format!(
                    "the sse server sent no answer in {}s",
                    wait.as_secs()
                ))
            }
        }
    }
}
