use std::{
    io::{BufReader, Cursor, Write},
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};

use serde_json::{Value, json};

use crate::mcp::{Child, own::serve_on, proxy::run};

const COOEE_TOOLS: [&str; 13] = [
    "ask_persona",
    "create_routine",
    "history",
    "mail",
    "propose_server",
    "react",
    "remember",
    "secret",
    "send_file",
    "skill",
    "stop_routine",
    "update_persona",
    "show",
];

fn lines(out: &Mutex<Vec<u8>>) -> Vec<Value> {
    let out = out.lock().unwrap();
    String::from_utf8_lossy(&out)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn own_server_input() -> String {
    [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26" } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "remember", "arguments": { "text": "x" } } }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "propose_server", "arguments": {} } }),
        json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "look", "arguments": { "a": 1 } } }),
        json!({ "jsonrpc": "2.0", "id": 6, "method": "nope" }),
    ]
    .iter()
    .fold(String::new(), |t, m| t + &format!("{m}\nnot json\n"))
}

fn fake_ask(seen: &Mutex<Vec<(String, Value)>>, path: &str, body: &Value) -> Result<Value, String> {
    seen.lock().unwrap().push((path.to_owned(), body.clone()));
    match path {
        "/mcp/agent/chief/tools" => {
            Ok(json!([{ "name": "show" }, { "name": "react", "description": "chief's" }]))
        }
        "/mcp/agent/remember" => Ok(json!({ "text": "noted", "image": "iVBOR" })),
        "/mcp/agent/propose" => Ok(json!({})),
        "/mcp/agent/chief" => Err("NOT_HERE: no such tool".to_owned()),
        _ => Ok(json!("said")),
    }
}

#[test]
fn cooees_own_server_lists_its_tools_and_chiefs_and_routes_each_call() {
    let asked: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let seen = Arc::clone(&asked);
    let out = Mutex::new(Vec::new());
    serve_on(
        ("t1", false),
        Cursor::new(own_server_input()),
        &out,
        &move |p, b| fake_ask(&seen, p, b),
    );
    let got = lines(&out);
    assert_eq!(got.len(), 6, "a notification gets no answer");
    assert_eq!(got[0]["result"]["protocolVersion"], "2025-03-26");
    let tools: Vec<&str> = got[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    let mut want = COOEE_TOOLS.to_vec();
    want.retain(|t| *t != "react");
    want.push("react");
    assert_eq!(tools, want, "Chief's tool of a name replaces cooee's");
    assert_eq!(
        got[2]["result"]["content"],
        json!([{ "type": "text", "text": "noted" }, { "type": "image", "data": "iVBOR", "mimeType": "image/png" }])
    );
    let proposed = got[3]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(proposed.starts_with("Proposed.") && proposed.contains("Nothing has run"));
    assert_eq!(
        (
            got[4]["result"]["isError"].as_bool(),
            got[4]["result"]["content"][0]["text"].as_str()
        ),
        (Some(true), Some("NOT_HERE: no such tool"))
    );
    assert_eq!(got[5]["error"]["message"], "no method nope");
    let asked = asked.lock().unwrap();
    assert_eq!(
        asked[1],
        (
            "/mcp/agent/remember".to_owned(),
            json!({ "thread": "t1", "server": { "text": "x" } })
        )
    );
    assert_eq!(
        asked[3].1,
        json!({ "thread": "t1", "server": { "tool": "look", "arguments": { "a": 1 } } })
    );
}

#[derive(Default)]
struct WatchOut {
    buf: Vec<u8>,
    changed: Arc<Condvar>,
}

impl Write for WatchOut {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(buf);
        self.changed.notify_all();
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn wait_lines(out: &Mutex<WatchOut>, changed: &Condvar, count: usize) -> Vec<Value> {
    let guard = out.lock().unwrap();
    let (guard, _) = changed
        .wait_timeout_while(guard, Duration::from_secs(10), |w| {
            String::from_utf8_lossy(&w.buf).lines().count() < count
        })
        .unwrap();
    String::from_utf8_lossy(&guard.buf)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

const SERVER: &str = r#"while IFS= read -r l; do
  id=$(printf '%s' "$l" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  [ -z "$id" ] && continue
  case "$l" in
    *tools/list*) printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"a"},{"name":"b"}]}}\n' "$id" ;;
    *) printf '{"jsonrpc":"2.0","id":%s,"result":{"ran":"%s"}}\n' "$id" "$SAID" ;;
  esac
done"#;

#[test]
fn the_proxy_runs_a_command_server_with_only_its_allowed_tools_and_checks_each_call() {
    let child = Child {
        command: "sh".to_owned(),
        args: vec!["-c".to_owned(), SERVER.to_owned()],
        env: vec![("SAID".to_owned(), "resolved".to_owned())],
        tools: Some(vec!["a".to_owned()]),
    };
    let (reader, mut writer) = std::io::pipe().unwrap();
    let changed = Arc::new(Condvar::new());
    let out = Arc::new(Mutex::new(WatchOut {
        buf: Vec::new(),
        changed: Arc::clone(&changed),
    }));
    let o = Arc::clone(&out);
    let ran = std::thread::spawn(move || {
        run(&child, BufReader::new(reader), &o, |m| {
            match m.pointer("/params/name").and_then(Value::as_str) {
                Some("a") => Ok(()),
                n => Err(format!("tool {} isn't allowed", n.unwrap_or_default())),
            }
        })
    });
    for m in [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "b" } }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "a" } }),
        json!([{ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "b" } }]),
    ] {
        writeln!(writer, "{m}").unwrap();
    }
    let _ = wait_lines(&out, &changed, 4);
    drop(writer);
    ran.join().unwrap().unwrap();
    let got: Vec<Value> = String::from_utf8_lossy(&out.lock().unwrap().buf)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let by = |id: u64| got.iter().find(|m| m["id"] == id).unwrap().clone();
    assert_eq!(
        by(1)["result"]["tools"],
        json!([{ "name": "a" }]),
        "only the pick's tools"
    );
    assert_eq!(
        by(2)["error"],
        json!({ "code": -32602, "message": "tool b isn't allowed" })
    );
    assert_eq!(by(3)["result"]["ran"], "resolved", "its env reaches it");
    let refused: Vec<&Value> = got.iter().filter(|m| m["id"].is_null()).collect();
    assert_eq!(refused.len(), 1, "a batch is refused, never run: {got:?}");
    assert_eq!(refused[0]["error"]["code"], -32600);
    assert!(
        got.iter().all(|m| m["id"] != 4),
        "its call never reached the server"
    );
}
