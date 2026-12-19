//! The routines, Settings › routines' caps, the New routine form, and the `[hooks]` listener.

use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
};

use cooee_core::{
    api::{RoutineGuards, Said},
    routines::Routine,
};
use serde_json::json;

use crate::served;

#[test]
fn the_routines_start_empty_and_the_default_cap_is_set() {
    let (cooee, _shed) = served("api-routines", "");
    assert_eq!(cooee.typed::<Vec<Routine>>("/routines"), []);
    let g: RoutineGuards = cooee.typed("/routines/guards");
    assert_eq!((g.per_day, g.rows.len(), g.beats.len()), (24, 0, 0));
    let set: RoutineGuards = cooee.post("/routines/cap", &json!({ "per_day": "5" }));
    assert_eq!(set.per_day, 5);
    let bad = cooee.send("POST", "/routines/cap", &[], &json!({ "per_day": "lots" }));
    assert_eq!(bad.status, 400, "{}", bad.text());
}

#[test]
fn a_routine_that_isnt_there_cant_be_edited_or_resumed() {
    let (cooee, _shed) = served("api-routine-gone", "");
    let r = cooee.send("POST", "/routines/r-1", &[], &json!({ "name": "x" }));
    assert_eq!(r.status, 400);
    assert!(r.text().contains("no routine r-1"), "{}", r.text());
    assert_eq!(
        cooee
            .send("POST", "/routines/r-1/resume", &[], &json!({}))
            .status,
        400
    );
    let r = cooee.send("DELETE", "/routines/r-1", &[], &json!({}));
    assert_eq!(r.typed::<Said>().text, "deleted");
    let r = cooee.send("POST", "/routines/r-1", &[], &json!({ "bogus": 1 }));
    assert_eq!(r.status, 400, "an edit is typed: {}", r.text());
}

#[test]
fn the_new_routine_form_needs_its_chat() {
    let (cooee, _shed) = served("api-routine-form", "");
    assert_eq!(cooee.get("/threads/nope/routine").status, 404);
    let draft = json!({ "name": "Brief", "agent": "Ada", "prompt": "Brief me", "repeat": "Every day", "time": "08:00" });
    assert_eq!(
        cooee
            .send("POST", "/threads/nope/routine", &[], &draft)
            .status,
        404
    );
}

#[test]
fn an_agents_routine_tools_need_its_threads_token() {
    let (cooee, _shed) = served("api-routine-mcp", "");
    let other = cooee.stranger();
    let bearer = [("Authorization", "Bearer nope")];
    let ask = json!({ "thread": "t", "server": { "id": "r-1" } });
    let r = other.send("POST", "/mcp/agent/routine/stop", &bearer, &ask);
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(r.text().contains("MCP token"), "{}", r.text());
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn post(port: u16, path: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let body = "{}";
    write!(
        s,
        "POST {path} HTTP/1.0\r\nHost: x\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn the_hooks_listener_answers_only_its_hooks() {
    let port = free_port();
    let hooks = format!(
        "[hooks]\nbind = \"127.0.0.1:{port}\"\nurl = \"https://mac.example/hooks/github\"\n"
    );
    let (_cooee, _shed) = served("api-hooks", &hooks);
    let github = post(port, "/hooks/github");
    assert!(
        github.starts_with("HTTP/1.0 503"),
        "no webhook secret yet: {github}"
    );
    assert!(github.contains("GITHUB_WEBHOOK_SECRET"), "{github}");
    let inbound = post(port, "/hooks/in/r-1");
    assert!(inbound.starts_with("HTTP/1.0 404"), "{inbound}");
    let api = post(port, "/api/v1/status");
    assert!(
        api.starts_with("HTTP/1.0 404"),
        "nothing but the hooks: {api}"
    );
}
