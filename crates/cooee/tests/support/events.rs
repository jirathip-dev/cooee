use std::{
    io::{BufRead, BufReader},
    net::TcpStream,
};

use cooee_core::api::StreamEvent;

/// An open SSE stream, past its head.
pub struct Events(pub BufReader<TcpStream>);

/// One SSE event: its id and the typed event.
#[derive(Debug, Clone)]
pub struct Sse {
    pub id: String,
    pub event: StreamEvent,
}

impl Events {
    /// The next event (keep-alive comments skipped), or none when the stream ended.
    pub fn try_next(&mut self) -> Option<Sse> {
        let (mut id, mut name, mut data) = (String::new(), String::new(), String::new());
        loop {
            let mut line = String::new();
            if self.0.read_line(&mut line).unwrap() == 0 {
                return None;
            }
            let line = line.trim_end_matches(['\r', '\n']);
            match line.split_once(':') {
                Some(("id", v)) => v.trim_start().clone_into(&mut id),
                Some(("event", v)) => v.trim_start().clone_into(&mut name),
                Some(("data", v)) => v.trim_start().clone_into(&mut data),
                _ if line.is_empty() && !name.is_empty() => {
                    let event = StreamEvent::parse(&name, &data)
                        .unwrap_or_else(|e| panic!("{name} {data}: {e}"));
                    return Some(Sse { id, event });
                }
                _ => {}
            }
        }
    }

    /// The next event, which must come.
    pub fn next(&mut self) -> Sse {
        self.try_next().expect("the stream ended")
    }

    /// Events until one matches `f` (included).
    pub fn until(&mut self, f: impl Fn(&Sse) -> bool) -> Vec<Sse> {
        let mut out = Vec::new();
        loop {
            let e = self.next();
            let done = f(&e);
            out.push(e);
            if done {
                return out;
            }
        }
    }
}

/// Whether `e` is an `item` event.
pub fn is_item(e: &Sse) -> bool {
    matches!(e.event, StreamEvent::Item(_))
}

impl super::Cooee {
    /// Opens the typed event stream at `path` below the API, with `extra` header lines.
    pub fn events(&self, path: &str, extra: &str) -> Events {
        let stream = self.sse(path, extra);
        let most = std::time::Duration::from_secs(60);
        stream.get_ref().set_read_timeout(Some(most)).unwrap();
        Events(stream)
    }
}
