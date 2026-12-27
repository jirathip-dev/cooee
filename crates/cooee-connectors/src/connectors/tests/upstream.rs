use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
};

use serde_json::{Value, json};

use super::fake::{Answer, FILES, Seen, Web, json};
use crate::{
    agents::Agent,
    connectors::{Allowed, Call, Connectors, Net, Raise, Reply, Stream},
    mcp::{Pick, Server},
};

const BASE: &str = "http://127.0.0.1:9";

const fn now() -> u64 {
    1_700_000_000_000
}

fn dyn_net<T: Net + 'static>(net: &Arc<T>) -> Arc<dyn Net> {
    let cloned: Arc<T> = Arc::clone(net);
    cloned
}

fn data(name: &str) -> PathBuf {
    let d = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-upstream-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&d).ok();
    fs::create_dir_all(&d).unwrap();
    d
}

fn web(s: &Seen) -> Answer {
    let msg: Value = serde_json::from_str(&s.body).unwrap_or_default();
    let id = msg.get("id").cloned().unwrap_or_default();
    let result = match msg["method"].as_str() {
        Some("initialize") => json!({ "protocolVersion": "2025-06-18" }),
        Some("tools/list") => {
            json!({ "tools": [{ "name": "a" }, { "name": "b" }, { "name": "c" }] })
        }
        Some("tools/call") => {
            json!({ "content": [{ "type": "text", "text": format!("{} ran", msg["params"]["name"].as_str().unwrap()) }] })
        }
        _ => return json(202, &json!(null)),
    };
    let body = json!({ "jsonrpc": "2.0", "id": id, "result": result });
    let head = vec![
        "Content-Type: text/event-stream".to_owned(),
        "Mcp-Session-Id: s-1".to_owned(),
    ];
    (200, head, format!("event: message\ndata: {body}\n"))
}

fn server() -> Server {
    Server {
        name: "web".to_owned(),
        kind: "http".to_owned(),
        url: format!("{BASE}/mcp"),
        read: vec!["a".to_owned()],
        enabled: true,
        ..Server::default()
    }
}

fn persona() -> Agent {
    Agent {
        name: "Web".to_owned(),
        ..Agent::default()
    }
}

fn msg(id: u64, method: &str, params: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

type Cards = Arc<Mutex<Vec<String>>>;

fn call((c, s, pick): (&Connectors, &Server, &Pick), raise: Raise<'_>, m: &Value) -> Vec<Value> {
    let persona = persona();
    let granted = || Ok((pick.clone(), s.clone()));
    let check = |tool: &str| crate::mcp::allowed(pick, ("web", tool));
    let call = Call {
        thread: "t1",
        persona: &persona,
        pick,
        server: s,
        granted: &granted,
        check: &check,
        raise,
    };
    c.rpc(&call, m, &now).unwrap()
}

fn text(got: &[Value]) -> String {
    let r = &got[0];
    r.pointer("/result/content/0/text")
        .or_else(|| r.pointer("/error/message"))
        .and_then(Value::as_str)
        .unwrap()
        .to_owned()
}

#[test]
fn a_streamable_http_server_keeps_its_session_and_offers_only_the_picks_tools() {
    let net = Arc::new(Web::new(web));
    let c = Connectors::new(&data("http"), FILES, dyn_net(&net));
    let (s, all) = (
        server(),
        Pick {
            server: "web".to_owned(),
            tools: None,
            account: None,
        },
    );
    let some = Pick {
        tools: Some(vec!["a".to_owned(), "b".to_owned()]),
        ..all.clone()
    };
    let never =
        |_: &str, _: (String, String), _: Allowed| -> Result<(), String> { panic!("no card") };
    call((&c, &s, &all), &never, &msg(1, "initialize", &json!({})));
    let listed = call((&c, &s, &some), &never, &msg(2, "tools/list", &json!({})));
    let names: Vec<&str> = listed[0]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["a", "b"]);
    let last = net.seen.lock().unwrap().last().unwrap().headers.clone();
    assert!(
        last.contains(&"Mcp-Session-Id: s-1".to_owned())
            && last.contains(&"MCP-Protocol-Version: 2025-06-18".to_owned()),
        "{last:?}"
    );
    let ran = call(
        (&c, &s, &some),
        &never,
        &msg(3, "tools/call", &json!({ "name": "a" })),
    );
    assert_eq!(text(&ran), "a ran", "a read runs with no card");
    let refused = call(
        (&c, &s, &some),
        &never,
        &msg(4, "tools/call", &json!({ "name": "c" })),
    );
    assert!(
        text(&refused).contains("tool c isn't allowed"),
        "{refused:?}"
    );
}

#[test]
fn a_write_tool_runs_only_once_its_card_is_allowed() {
    let net = Arc::new(Web::new(web));
    let c = Connectors::new(&data("gate"), FILES, dyn_net(&net));
    let (s, pick) = (
        server(),
        Pick {
            server: "web".to_owned(),
            tools: None,
            account: None,
        },
    );
    let sent = |tool: &str| {
        let name = format!("\"name\":\"{tool}\"");
        net.seen
            .lock()
            .unwrap()
            .iter()
            .filter(|h| h.body.contains(&name))
            .count()
    };
    for (tool, allow) in [("b", true), ("c", false)] {
        let cards: Cards = Arc::default();
        let held = Arc::clone(&cards);
        let raise = move |thread: &str, (what, _): (String, String), ok: Allowed| {
            assert_eq!(thread, "t1");
            held.lock().unwrap().push(what);
            if allow {
                std::thread::spawn(ok);
            }
            Ok(())
        };
        let m = msg(
            5,
            "tools/call",
            &json!({ "name": tool, "arguments": { "title": "Fix it" } }),
        );
        let got = call((&c, &s, &pick), &raise, &m);
        assert_eq!(
            cards.lock().unwrap().as_slice(),
            [format!("Web · web: {tool} {{\"title\":\"Fix it\"}}")]
        );
        if allow {
            assert_eq!((text(&got), sent(tool)), ("b ran".to_owned(), 1));
        } else {
            assert_eq!(
                text(&got),
                "the owner didn't allow c: its card was declined or expired"
            );
            assert_eq!(sent(tool), 0, "nothing is sent unless the owner allows it");
        }
    }
}

struct Sse {
    tx: Mutex<Option<mpsc::Sender<String>>>,
    rx: Mutex<Option<mpsc::Receiver<String>>>,
    endpoint: &'static str,
    quiet: Mutex<bool>,
}

impl Net for Sse {
    fn fetch(
        &self,
        _: &str,
        url: &str,
        _: &[String],
        body: Option<&[u8]>,
    ) -> Result<Reply, String> {
        assert_eq!(url, format!("{BASE}/messages?s=1"));
        let msg: Value = serde_json::from_slice(body.unwrap()).unwrap();
        let answer =
            json!({ "jsonrpc": "2.0", "id": msg["id"], "result": { "said": msg["method"] } });
        let tx = self.tx.lock().unwrap();
        if let Some(tx) = tx.as_ref().filter(|_| !*self.quiet.lock().unwrap()) {
            tx.send(format!("data: {answer}")).unwrap();
        }
        Ok(Reply {
            status: 202,
            body: String::new(),
        })
    }

    fn stream(&self, _: &str, _: &str, _: &[String], _: Option<&[u8]>) -> Result<Stream, String> {
        let rx = self.rx.lock().unwrap().take().unwrap();
        let first = [
            "event: endpoint".to_owned(),
            format!("data: {}", self.endpoint),
        ];
        Ok(Stream {
            status: 200,
            head: Vec::new(),
            lines: Box::new(first.into_iter().chain(rx)),
            stop: Box::new(|| {}),
        })
    }
}

fn sse(endpoint: &'static str) -> Arc<Sse> {
    let (tx, rx) = mpsc::channel();
    Arc::new(Sse {
        tx: Mutex::new(Some(tx)),
        rx: Mutex::new(Some(rx)),
        endpoint,
        quiet: Mutex::new(false),
    })
}

fn sse_server() -> (Server, Pick) {
    let s = Server {
        kind: "sse".to_owned(),
        url: format!("{BASE}/sse"),
        ..server()
    };
    let pick = Pick {
        server: "web".to_owned(),
        tools: None,
        account: None,
    };
    (s, pick)
}

#[test]
fn an_sse_call_ends_when_its_answer_never_comes_or_the_stream_closed() {
    let (s, pick) = sse_server();
    let never =
        |_: &str, _: (String, String), _: Allowed| -> Result<(), String> { panic!("no card") };
    let persona = persona();
    let granted = || Ok((pick.clone(), s.clone()));
    let check = |_: &str| Ok(());
    let call = Call {
        thread: "t1",
        persona: &persona,
        pick: &pick,
        server: &s,
        granted: &granted,
        check: &check,
        raise: &never,
    };
    let net = sse("/messages?s=1");
    *net.quiet.lock().unwrap() = true;
    let wait = std::time::Duration::from_millis(50);
    let c = Connectors::new(&data("sse-quiet"), FILES, net).with_answer_wait(wait);
    let e = c.rpc(&call, &msg(1, "ping", &json!({})), &now).unwrap_err();
    assert_eq!(e, "the sse server sent no answer in 0s");
    let net = sse("/messages?s=1");
    let c = Connectors::new(&data("sse-closed"), FILES, dyn_net(&net)).with_answer_wait(wait * 100);
    let ok = c.rpc(&call, &msg(2, "ping", &json!({})), &now).unwrap();
    assert_eq!(ok[0]["result"]["said"], "ping");
    net.tx.lock().unwrap().take();
    let e = c.rpc(&call, &msg(3, "ping", &json!({})), &now).unwrap_err();
    assert_eq!(
        e, "the sse stream closed",
        "a call on a closed stream doesn't wait"
    );
}

#[test]
fn an_sse_server_answers_on_its_stream_and_only_on_its_own_origin() {
    let (s, pick) = sse_server();
    let never =
        |_: &str, _: (String, String), _: Allowed| -> Result<(), String> { panic!("no card") };
    let c = Connectors::new(&data("sse"), FILES, sse("/messages?s=1"));
    let got = call((&c, &s, &pick), &never, &msg(9, "ping", &json!({})));
    assert_eq!(got[0]["result"]["said"], "ping");
    let c = Connectors::new(
        &data("sse-away"),
        FILES,
        sse("https://evil.example/messages"),
    );
    let persona = persona();
    let granted = || Ok((pick.clone(), s.clone()));
    let check = |_: &str| Ok(());
    let call = Call {
        thread: "t1",
        persona: &persona,
        pick: &pick,
        server: &s,
        granted: &granted,
        check: &check,
        raise: &never,
    };
    let e = c.rpc(&call, &msg(1, "ping", &json!({})), &now).unwrap_err();
    assert!(e.contains("isn't on http://127.0.0.1:9"), "{e}");
}
