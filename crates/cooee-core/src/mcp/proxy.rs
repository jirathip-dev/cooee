use std::{
    collections::HashSet,
    io::{self, BufRead, Write},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
};

use serde_json::{Value, json};

use super::{
    Child, Grant,
    grant::{ask, grant, said},
    rpc::{error, only, put, unbatched},
    upstream::{Upstream, open},
};

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `cooee mcp proxy <server> --thread <id>`: forwards the agent's stdio to the server and back, with only the thread's allowed tools; cooee checks each `tools/call` again (a closed thread's token stops working).
pub fn proxy(server: &str, thread: &str) -> Result<(), String> {
    let out = Arc::new(Mutex::new(io::stdout()));
    let input = io::stdin().lock();
    match grant(server, thread)? {
        Grant::Run(child) => run(&child, input, &out, |msg| check_call((thread, server), msg)),
        Grant::Pipe => {
            pipe((server, thread), input, &out);
            Ok(())
        }
    }
}

fn pipe<W: Write + Send + 'static>(
    (server, thread): (&str, &str),
    input: impl BufRead,
    out: &Arc<Mutex<W>>,
) {
    for line in input.lines().map_while(Result::ok) {
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(refused) = unbatched(&message) {
            put(out, &refused);
            continue;
        }
        let long = message.get("method").and_then(Value::as_str) == Some("tools/call");
        let (out, id) = (Arc::clone(out), message.get("id").cloned());
        let body = json!({ "thread": thread, "server": server, "message": message });
        let one = move || match said("/mcp/agent/rpc", &body) {
            Ok(lines) => lines
                .lines()
                .filter_map(|l| serde_json::from_str(l).ok())
                .for_each(|m| put(&out, &m)),
            Err(why) => {
                if let Some(id) = id {
                    put(&out, &error(&id, -32000, &why));
                }
            }
        };
        if long {
            std::thread::spawn(one);
        } else {
            one();
        }
    }
}

fn relay<W: Write>(msg: Value, o: &Mutex<W>, l: &Mutex<HashSet<String>>, tools: Option<&[String]>) {
    let id = msg.get("id").map_or_else(String::new, Value::to_string);
    let listed = msg.get("method").is_none() && held(l).remove(&id);
    put(o, &if listed { only(msg, tools) } else { msg });
}

fn check_call((thread, server): (&str, &str), msg: &Value) -> Result<(), String> {
    let name = msg
        .pointer("/params/name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let checked = json!({ "server": server, "tool": name });
    ask(
        "/mcp/agent/call",
        &json!({ "thread": thread, "server": checked }),
    )
    .map(drop)
}

/// Runs command server `g` for the agent's lines on `input`, its answers to `out`: a `tools/list` answer keeps only
/// the allowed tools, a `tools/call` runs only once `check` passes.
pub(super) fn run<W: Write + Send + 'static>(
    g: &Child,
    input: impl BufRead,
    out: &Arc<Mutex<W>>,
    check: impl Fn(&Value) -> Result<(), String>,
) -> Result<(), String> {
    let (tx, rx): (Sender<Value>, Receiver<Value>) = mpsc::channel();
    let up = Arc::new(Mutex::new(open(g, tx)?));
    let lists: Arc<Mutex<HashSet<String>>> = Arc::default();
    let (o, l) = (Arc::clone(out), Arc::clone(&lists));
    let tools = g.tools.clone();
    std::thread::spawn(move || {
        for msg in rx {
            relay(msg, &o, &l, tools.as_deref());
        }
    });
    for line in input.lines().map_while(Result::ok) {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(refused) = unbatched(&msg) {
            put(out, &refused);
            continue;
        }
        let id = msg.get("id").cloned().unwrap_or(Value::Null);
        match msg.get("method").and_then(Value::as_str) {
            Some("tools/list") => {
                held(&lists).insert(id.to_string());
            }
            Some("tools/call") => {
                if let Err(why) = check(&msg) {
                    put(out, &error(&id, -32602, &why));
                    continue;
                }
            }
            _ => {}
        }
        held(&up).send(&msg)?;
    }
    let Upstream(child, _) = &mut *held(&up);
    child.kill().ok();
    child.wait().ok();
    Ok(())
}
