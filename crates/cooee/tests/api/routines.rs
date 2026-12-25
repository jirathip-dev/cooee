use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

use cooee_core::{
    agents::Agent,
    api::{PersonaPanel, RoutineDraft, RoutineGuards, RoutineKey, RoutineSave, RoutineSheet, Said},
    routines::Routine,
    write_private,
};
use serde_json::json;

use super::threads::{chat, create};
use crate::{
    served,
    support::{Cooee, Reply},
};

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

fn bot(cooee: &Cooee) -> String {
    let made: Agent = cooee.post("/personas", &json!({ "name": "Ada", "agent": "fake-acp" }));
    made.id
}

fn save(cooee: &Cooee, sheet: &RoutineSheet) -> Reply {
    let save = RoutineSave {
        draft: sheet.draft.clone(),
        on: sheet.on,
    };
    cooee.send("PUT", &format!("/routines/{}", sheet.id), &[], &save)
}

#[test]
fn a_new_routine_needs_its_chat() {
    let (cooee, _shed) = served("api-routine-form", "");
    assert_eq!(cooee.get("/threads/nope/routine").status, 404);
    let draft = json!({ "name": "Brief", "agent": "ada", "prompt": "Brief me", "time": "8:00" });
    let r = cooee.send("POST", "/threads/nope/routine", &[], &draft);
    assert_eq!(r.status, 404);
    assert_eq!(cooee.get("/routines/r-1").status, 400);
}

#[test]
fn a_routine_is_made_listed_edited_and_still_there_after_a_restart() {
    let (cooee, shed) = chat("api-routine-sheet");
    let agent = bot(&cooee);
    let path = format!("/threads/{}/routine", create(&cooee, "hi"));
    let blank: RoutineSheet = cooee.typed(&path);
    assert_eq!((blank.id.as_str(), blank.draft.time.as_str()), ("", "9:00"));
    let draft = RoutineDraft {
        name: "Morning plan".to_owned(),
        prompt: "Read my calendar.".to_owned(),
        time: "7.30".to_owned(),
        agent: agent.clone(),
        ..blank.draft
    };
    let r = cooee.send("POST", &path, &[], &draft);
    assert_eq!(r.status, 400);
    assert!(
        r.text().contains("BAD_TIME: Write the time"),
        "{}",
        r.text()
    );
    let time = "7:30".to_owned();
    let mut made: RoutineSheet = cooee.post(&path, &RoutineDraft { time, ..draft });
    assert!(made.next.starts_with("next run t"), "{}", made.next);
    let panel: PersonaPanel = cooee.typed(&format!("/personas/{agent}/panel"));
    let row = panel.routines.iter().find(|r| r.id == made.id).unwrap();
    assert_eq!(row.when, "Every day at 7:30");

    made.draft.time = "8:15".to_owned();
    made.on = false;
    let saved: RoutineSheet = save(&cooee, &made).typed();
    assert_eq!((saved.draft.time.as_str(), saved.on), ("8:15", false));
    made.draft.prompt.clear();
    let r = save(&cooee, &made);
    assert!(
        r.text().contains("BAD_PROMPT: Say what to do."),
        "{}",
        r.text()
    );

    let dir = cooee.data.parent().unwrap().to_owned();
    drop(cooee);
    let again = Cooee::start(&dir, &shed.dir, "");
    let kept: RoutineSheet = again.typed(&format!("/routines/{}", made.id));
    assert_eq!(kept.draft, saved.draft);
}

#[test]
fn a_webhooks_sheet_has_its_address_and_only_its_own_call_has_the_key() {
    let hooks = "[hooks]\nbind = \"127.0.0.1:0\"\nurl = \"https://mac.example/hooks/github\"\n";
    let (cooee, _shed) = served("api-routine-key", hooks);
    let who = "{ agent = \"fake-acp\", account = \"\", profile = \"ada\", folder = \"/\", model = \"\", effort = \"\" }";
    let one = |n: u8, secret: &str| {
        format!(
            "[[routine]]\nid = \"r-{n}\"\nname = \"Bell\"\nprompt = \"Look.\"\nplace = {{ in = \"new_thread\", who = {who} }}\nwebhook = {{ secret = \"{secret}\" }}\n"
        )
    };
    let toml = one(1, "ROUTINE_1") + &one(2, "BELL");
    fs::write(cooee.config.with_file_name("routines.toml"), toml).unwrap();
    let secrets = cooee.data.join("secrets");
    for name in ["ROUTINE_1", "BELL"] {
        write_private(&secrets.join(name), b"s3cret").unwrap();
    }
    let r = cooee.get("/routines/r-1");
    assert!(!r.text().contains("s3cret"), "{}", r.text());
    let sheet: RoutineSheet = r.typed();
    assert_eq!(
        sheet.url.as_deref(),
        Some("https://mac.example/hooks/in/r-1")
    );
    let key: RoutineKey = cooee.typed("/routines/r-1/key");
    assert_eq!(key.key, "s3cret");
    let named = cooee.get("/routines/r-2/key");
    assert_eq!(named.status, 400, "a secret the owner named needs Face ID");
    assert!(!named.text().contains("s3cret"), "{}", named.text());
    assert_eq!(cooee.stranger().get("/routines/r-1/key").status, 401);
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

#[test]
fn the_hooks_listener_reads_a_late_body_before_it_refuses_the_call() {
    let port = free_port();
    let hooks = format!(
        "[hooks]\nbind = \"127.0.0.1:{port}\"\nurl = \"https://mac.example/hooks/github\"\n"
    );
    let (_cooee, _shed) = served("api-hooks-late", &hooks);
    for (call, status) in [("POST /hooks/nope", "404"), ("PUT /hooks/github", "405")] {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let head = format!("{call} HTTP/1.0\r\nHost: x\r\nContent-Length: 2\r\n\r\n");
        s.write_all(head.as_bytes()).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(300)))
            .unwrap();
        let early = s.peek(&mut [0; 1]);
        assert!(early.is_err(), "{call} was answered before its body");
        s.write_all(b"{}").unwrap();
        s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        assert!(out.starts_with(&format!("HTTP/1.0 {status}")), "{out}");
    }
}
