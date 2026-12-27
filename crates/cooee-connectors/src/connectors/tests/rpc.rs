use std::sync::Arc;

use serde_json::{Value, json};

use super::fake::{FILES, Web, json};
use crate::{
    agents::Agent,
    connectors::{Allowed, Call, Connectors, IDLE, Net, lock},
    mcp::{Pick, Server},
};

fn connectors(name: &str, net: &Arc<Web>) -> Connectors {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-rpc-{name}-{}", std::process::id())),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let cloned: Arc<Web> = Arc::clone(net);
    let net: Arc<dyn Net> = cloned;
    Connectors::new(&dir, FILES, net)
}

fn server() -> Server {
    Server {
        name: "web".to_owned(),
        kind: "http".to_owned(),
        url: "http://127.0.0.1:9/mcp".to_owned(),
        read: vec!["a".to_owned()],
        enabled: true,
        ..Server::default()
    }
}

fn pick() -> Pick {
    Pick {
        server: "web".to_owned(),
        tools: None,
        account: None,
    }
}

fn send(
    c: &Connectors,
    thread: &str,
    check: &dyn Fn(&str) -> Result<(), String>,
    m: &Value,
    now: u64,
) -> Vec<Value> {
    let (persona, server, pick) = (Agent::default(), server(), pick());
    let raise =
        |_: &str, _: (String, String), _: Allowed| -> Result<(), String> { panic!("no card") };
    let call = Call {
        thread,
        persona: &persona,
        pick: &pick,
        server: &server,
        granted: &|| Ok((pick.clone(), server.clone())),
        check,
        raise: &raise,
    };
    c.rpc(&call, m, &|| now).unwrap()
}

#[test]
fn a_batch_is_refused_so_its_write_call_never_skips_the_card() {
    let net = Arc::new(Web::new(|_| json(200, &json!({}))));
    let c = connectors("batch", &net);
    let check = |_: &str| -> Result<(), String> { panic!("a batch is never checked") };
    let batch = json!([
        { "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "write" } },
    ]);
    let got = send(&c, "t1", &check, &batch, 0);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0]["error"]["code"], -32600, "{got:?}");
    assert!(net.seen.lock().unwrap().is_empty(), "nothing is sent");
}

#[test]
fn a_session_no_call_used_for_a_while_is_let_go() {
    let net = Arc::new(Web::new(|_| {
        json(200, &json!({ "jsonrpc": "2.0", "id": 1, "result": {} }))
    }));
    let c = connectors("idle", &net);
    let ok = |_: &str| Ok(());
    let ping = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
    send(&c, "t1", &ok, &ping, 1_000);
    send(&c, "t2", &ok, &ping, 1_000 + IDLE / 2);
    assert_eq!(lock(&c.sessions).len(), 2);
    send(&c, "t2", &ok, &ping, 1_000 + IDLE + 1);
    let held: Vec<String> = lock(&c.sessions).keys().map(|k| k.0.clone()).collect();
    assert_eq!(held, ["t2"], "t1's went quiet; t2's was used");
}
