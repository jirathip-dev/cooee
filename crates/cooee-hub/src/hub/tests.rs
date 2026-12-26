use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use cooee_core::shed_proto::{ApprovalOption, Event, EventKind, Method, Reported, RunParams};
use cooee_core::{Config, Providers, Shed, api::StreamEvent};
use serde_json::json;
use shed_client::fake::Server;
use tokio::sync::broadcast;

use super::*;

pub(super) fn hub(dir: &Path) -> Arc<Hub> {
    Hub::open(Seed {
        shed: Shed::new(Some(&dir.join("no-shed-dir"))),
        providers: Providers::default(),
        data: &dir.join("data"),
        config: &Config::default(),
    })
    .unwrap()
}

pub(super) fn hub_on(dir: &Path, server: &Server) -> Arc<Hub> {
    hub_with(dir, server, Providers::default(), &Config::default())
}

pub(super) fn hub_with(
    dir: &Path,
    server: &Server,
    providers: Providers,
    config: &Config,
) -> Arc<Hub> {
    let follows = || {
        let seen = server.seen();
        seen.iter().filter(|(m, _)| *m == Method::Events).count()
    };
    let before = follows();
    let hub = Hub::open(Seed {
        shed: Shed::new(server.socket().parent()),
        providers,
        data: &dir.join("data"),
        config,
    })
    .unwrap();
    until(|| follows() > before);
    hub
}

pub(super) fn until(mut done: impl FnMut() -> bool) {
    let end = now() + 20_000;
    while !done() {
        assert!(now() < end, "never happened");
        std::thread::yield_now();
    }
}

pub(super) fn scratch(name: &str) -> PathBuf {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-hub-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&dir).ok();
    fs::create_dir_all(dir.join("data/threads")).unwrap();
    dir
}

pub(super) fn seed(dir: &Path, id: &str, lines: &str) {
    let threads = dir.join("data/threads");
    let meta = json!({ "format": 1, "thread": { "id": id, "title": id, "messages": [], "terminal": format!("cooee-{id}") } });
    fs::write(threads.join(format!("{id}.json")), meta.to_string()).unwrap();
    fs::write(threads.join(format!("{id}.jsonl")), lines).unwrap();
}

pub(super) fn event(id: &str, seq: u64, kind: EventKind) -> Event {
    Event {
        seq,
        name: format!("cooee-{id}"),
        labels: BTreeMap::new(),
        kind,
        replay: false,
        parent: None,
    }
}

pub(super) fn texts(rx: &mut broadcast::Receiver<Out>) -> Vec<Out> {
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

pub(super) fn joined(outs: &[Out]) -> String {
    outs.iter()
        .filter_map(|o| match &o.event {
            StreamEvent::Text(t) => Some(t.text.as_str()),
            _ => None,
        })
        .collect()
}

pub(super) fn text(t: &str) -> EventKind {
    EventKind::Text {
        text: t.into(),
        parent_call: None,
    }
}

pub(super) fn ask(
    id: String,
    tool: String,
    options: Vec<ApprovalOption>,
    call: Option<serde_json::Value>,
) -> EventKind {
    EventKind::ApprovalRequest {
        id,
        tool,
        options,
        call,
        parent_call: None,
    }
}

pub(super) fn followed(name: &str, dir: &Path) -> (Arc<Hub>, Server) {
    let server = Server::start().unwrap();
    alive(&server, name);
    (hub_on(dir, &server), server)
}

pub(super) fn alive(server: &Server, name: &str) {
    let terminal = json!({ "name": name, "labels": {}, "cwd": "/", "cmd": [], "keep": false, "state": "running",
        "reported": { "state": "done" }, "flow": { "state": "running", "since": 0, "row": "" } });
    server.answer(Method::Get, terminal.clone());
    server.answer(Method::State, terminal);
}

pub(super) fn state(state: &str, note: Option<&str>) -> EventKind {
    EventKind::State(Box::new(Reported {
        state: state.to_owned(),
        note: note.map(str::to_owned),
        ..Reported::default()
    }))
}

pub(super) fn report(server: &Server, state: &str) {
    let state = Reported {
        state: state.to_owned(),
        ..Reported::default()
    };
    server.with(|w| w.report("cooee-t", state)).unwrap();
}

pub(super) fn running(dir: &Path, state: &str) -> (Arc<Hub>, Server) {
    running_with(dir, state, "")
}

pub(super) fn due(dir: &Path, state: &str) -> (Arc<Hub>, Server) {
    let old =
        json!({ "id": 1, "at": 1, "seq": 0, "kind": "you", "text": "hello", "random_id": "m0" });
    let (hub, server) = running_with(dir, state, &format!("{old}\n"));
    "scout".clone_into(&mut lock(&hub.live("t").unwrap()).meta.profile);
    assert!(hub.fresh_due("t"));
    (hub, server)
}

pub(super) fn running_with(dir: &Path, state: &str, lines: &str) -> (Arc<Hub>, Server) {
    seed(dir, "t", lines);
    let server = Server::start().unwrap();
    let run = RunParams {
        name: Some("cooee-t".to_owned()),
        acp: Some("x".to_owned()),
        ..RunParams::default()
    };
    server.with(|w| w.run(run)).unwrap();
    let hub = hub_on(dir, &server);
    report(&server, state);
    until(|| !hub.thread("t").unwrap().1.state.is_empty());
    (hub, server)
}
