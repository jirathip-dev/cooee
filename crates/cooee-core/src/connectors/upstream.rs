use std::{
    collections::HashMap,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use serde_json::{Value, json};

use super::{HttpsUrl, Net, Transport, lock};
use crate::mcp::error;

#[derive(Default)]
pub(super) struct Http {
    id: Option<String>,
    version: Option<String>,
    hello: Option<Value>,
}

/// The calls waiting for their answers on an SSE stream; `None` once the stream has closed.
type Waiting = Arc<Mutex<Option<HashMap<String, mpsc::Sender<Value>>>>>;

/// An open session with a remote MCP server: streamable HTTP (its session id, protocol version and hello, to
/// start again on a 404), or SSE (its POST endpoint and the calls waiting for their answers on the stream).
pub(super) enum Session {
    Http { url: String, state: Mutex<Http> },
    Sse { endpoint: String, waiting: Waiting },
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

fn refused(msg: &Value, status: u16) -> Vec<Value> {
    let why = format!("the server answered HTTP {status}");
    msg.get("id")
        .map(|id| error(id, -32000, &why))
        .into_iter()
        .collect()
}

fn data(l: &str) -> Option<Value> {
    l.strip_prefix("data:")
        .and_then(|d| serde_json::from_str(d).ok())
}

impl Session {
    pub(super) fn open(
        net: &dyn Net,
        (url, transport): (&HttpsUrl, Transport),
        headers: &[String],
    ) -> Result<Self, String> {
        if transport == Transport::Http {
            return Ok(Self::Http {
                url: url.as_str().to_owned(),
                state: Mutex::default(),
            });
        }
        let mut all = vec!["Accept: text/event-stream".to_owned()];
        all.extend_from_slice(headers);
        let mut s = net.stream("GET", url.as_str(), &all, None)?;
        if !(200..300).contains(&s.status) {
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
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        let w = Arc::clone(&waiting);
        std::thread::spawn(move || {
            for l in s.by_ref() {
                if let Some((id, msg)) = data(&l).and_then(|m| Some((answer_to(&m)?, m)))
                    && let Some(tx) = lock(&w).as_mut().and_then(|w| w.remove(&id))
                {
                    tx.send(msg).ok();
                }
            }
            lock(&w).take();
        });
        Ok(Self::Sse { endpoint, waiting })
    }

    /// Sends `msg` with `headers`: its answers. An SSE answer is waited for `wait` at most.
    pub(super) fn send(
        &self,
        net: &dyn Net,
        (headers, wait): (&[String], Duration),
        msg: &Value,
    ) -> Result<Vec<Value>, String> {
        match self {
            Self::Http { url, state } => Self::http(net, (url, state), headers, msg),
            Self::Sse { endpoint, waiting } => {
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
                let r = net.fetch("POST", endpoint, &all, Some(body.as_bytes()));
                let Some((id, rx)) = rx else {
                    return r.map(|r| {
                        if r.ok() {
                            Vec::new()
                        } else {
                            refused(msg, r.status)
                        }
                    });
                };
                match r {
                    Ok(r) if r.ok() => {}
                    r => {
                        forget(&id);
                        return r.map(|r| refused(msg, r.status));
                    }
                }
                match rx.recv_timeout(wait) {
                    Ok(a) => Ok(vec![a]),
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
    }

    fn http(
        net: &dyn Net,
        h: (&str, &Mutex<Http>),
        headers: &[String],
        msg: &Value,
    ) -> Result<Vec<Value>, String> {
        let first = Self::post(net, h, headers, msg)?;
        let again = lock(h.1).hello.clone().filter(|_| first.0 == 404);
        let (status, got) = match again {
            Some(hello) => {
                lock(h.1).id = None;
                Self::post(net, h, headers, &hello)?;
                let ready = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
                Self::post(net, h, headers, &ready)?;
                Self::post(net, h, headers, msg)?
            }
            None => first,
        };
        if !(200..300).contains(&status) {
            return Ok(refused(msg, status));
        }
        if msg.get("method").and_then(Value::as_str) == Some("initialize") {
            let settled = got
                .iter()
                .find_map(|m| m.pointer("/result/protocolVersion"));
            let mut h = lock(h.1);
            h.version = settled.and_then(Value::as_str).map(str::to_owned);
            h.hello = Some(msg.clone());
        }
        Ok(got)
    }

    fn post(
        net: &dyn Net,
        (url, h): (&str, &Mutex<Http>),
        headers: &[String],
        msg: &Value,
    ) -> Result<(u16, Vec<Value>), String> {
        let (id, version) = {
            let h = lock(h);
            (h.id.clone(), h.version.clone())
        };
        let mut all = vec![
            "Content-Type: application/json".to_owned(),
            "Accept: application/json, text/event-stream".to_owned(),
        ];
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
        if !events {
            let text: String = s.by_ref().collect();
            let got = match serde_json::from_str(&text) {
                Ok(Value::Array(all)) => all,
                Ok(one) => vec![one],
                Err(_) => Vec::new(),
            };
            return Ok((status, got));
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
        Ok((status, got))
    }
}
