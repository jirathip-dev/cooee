use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use cooee_core::{
    Body, Store, Thread,
    agents::Agent,
    api::FileSend,
    shed_proto::{ErrorCode, ExecParams, ExecResult, Method, RpcError, RunParams},
};
use serde_json::{Value, json};
use shed_client::fake::Server;

use super::{
    super::tests::{hub_on, scratch, until},
    folder, machine,
};
use crate::hub::{Hub, HubError, Recipe, Upload, lock};

mod asks;
mod late;
mod lost;
mod off;
mod routines;

const THERE: &str = "/home/bot/scout";

pub(in crate::hub) fn shed_with_a_computer() -> Server {
    let server = Server::start().unwrap();
    runs_there(&server);
    server.answer(Method::Exec, json!(ExecResult::default()));
    server
}

fn runs_there(server: &Server) {
    server.handle(Method::Run, |w, p| {
        let mut run: RunParams = serde_json::from_value(p).unwrap();
        let mut name = run.name.take().unwrap();
        if let Some(machine) = run.machine.take() {
            name = format!("{machine}/{name}");
        }
        run.name = Some(name.clone());
        w.run(run)?;
        w.terminal(&name)?.session = serde_json::from_value(json!({ "id": "s" })).unwrap();
        w.write(&name, "shed: ACP session ready (s)");
        Ok(json!(w.terminal(&name)?))
    });
}

fn opened(name: &str, server: &Server) -> (PathBuf, Arc<Hub>) {
    let dir = scratch(name);
    let hub = hub_on(&dir, server);
    hub.listening("http://127.0.0.1:1/api/v1".to_owned());
    (dir, hub)
}

pub(in crate::hub) fn turn_on(dir: &Path) {
    fs::create_dir_all(dir.join("data/computer")).unwrap();
    fs::write(dir.join("data/computer/on"), "").unwrap();
}

pub(in crate::hub) fn scout() -> Recipe {
    Recipe {
        profile: "scout".to_owned(),
        away: Some(PathBuf::from(THERE)),
        ..Recipe::default()
    }
}

fn start(hub: &Hub, recipe: &Recipe) -> Thread {
    let id = hub.create("claude-acp", Path::new(""), "hello", "r1", recipe);
    hub.thread(&id.unwrap()).unwrap().0
}

fn last(server: &Server, method: Method) -> Option<Value> {
    let seen = server.seen();
    let last = seen.iter().rfind(|(m, _)| *m == method);
    last.map(|(_, p)| p.clone())
}

#[test]
fn only_a_bot_with_no_folder_of_its_own_has_one_on_the_computer() {
    let mut bot = Agent {
        id: "scout".to_owned(),
        ..Agent::default()
    };
    assert_eq!(folder(&bot), Some(PathBuf::from(THERE)));
    bot.folder = "/work".to_owned();
    assert_eq!(folder(&bot), None);
}

#[test]
fn a_bot_starts_on_its_computer_with_cooees_tools_and_only_while_that_is_on() {
    let server = shed_with_a_computer();
    let (dir, hub) = opened("away-start", &server);
    let here = start(&hub, &scout());
    assert_eq!(here.terminal, format!("cooee-{}", here.id));
    assert_eq!(last(&server, Method::Run).unwrap()["machine"], json!(null));
    assert_eq!(last(&server, Method::Exec), None);

    turn_on(&dir);
    let there = hub.create("claude-acp", Path::new(""), "hello", "r2", &scout());
    let there = hub.thread(&there.unwrap()).unwrap().0;
    assert_eq!(there.terminal, format!("cooee-computer/cooee-{}", there.id));
    assert_eq!(there.folder.as_deref(), Some(Path::new(THERE)));
    let made: ExecParams = serde_json::from_value(last(&server, Method::Exec).unwrap()).unwrap();
    assert_eq!(made.cmd, ["mkdir", "-p", "-m", "700", THERE]);
    assert_eq!(made.machine.as_deref(), Some("cooee-computer"));
    let run = last(&server, Method::Run).unwrap();
    assert_eq!(
        (&run["cwd"], &run["account"]),
        (&json!(THERE), &json!("default"))
    );
    let tools = &run["mcp_servers"][0];
    assert_eq!(tools["command"], "/usr/local/bin/cooee-tools");
    assert_eq!(tools["args"], json!(["cooee"]));
    let said = tools["env"][0]["value"].as_str().unwrap();
    assert!(
        said.starts_with(&format!("{} ", there.id)),
        "no address of this Mac"
    );
    let browser = &run["mcp_servers"][1];
    assert_eq!(
        browser["name"], "Browser",
        "no server the owner adds has a capital"
    );
    assert_eq!(browser["command"], "/usr/local/bin/cooee-browser");
    assert_eq!(browser["args"], json!(["scout"]), "its own window");

    "done".clone_into(&mut lock(&hub.live(&there.id).unwrap()).chat.turn.state);
    let codex = hub.switch(&there.id, "codex-acp", &Recipe::default());
    assert!(
        matches!(&codex, Err(HubError::Refused(w)) if w.contains("can't run on the bots' computer")),
        "{:?}",
        codex.err()
    );
}

#[test]
fn a_bot_whose_key_was_cancelled_gets_a_new_one_when_started_again() {
    let server = shed_with_a_computer();
    let (dir, hub) = opened("away-key", &server);
    turn_on(&dir);
    let chat = start(&hub, &scout());
    let runs = || {
        let seen = server.seen();
        seen.iter().filter(|(m, _)| *m == Method::Run).count()
    };
    let said = |stop_reason: &str| {
        let body = Body::Agent {
            text: "Failed to authenticate".to_owned(),
            stop_reason: stop_reason.to_owned(),
        };
        lock(&hub.live(&chat.id).unwrap()).chat.push(1, 1, body);
        hub.restart(&chat.id, &scout()).unwrap();
        hub.thread(&chat.id).unwrap().0.terminal
    };
    assert_eq!(said("end_turn"), chat.terminal, "its agent still runs");
    assert_eq!(runs(), 1);
    let again = said("auth_error");
    assert!(again.starts_with(&format!("{}-", chat.terminal)), "{again}");
    assert_eq!(runs(), 2);
}

#[test]
fn a_bot_working_in_its_home_moves_to_the_computer_at_its_next_fresh_start() {
    let server = shed_with_a_computer();
    let (dir, hub) = opened("away-moves", &server);
    let id = start(&hub, &scout()).id;
    turn_on(&dir);
    hub.renew(&id, &scout(), Some("the hotel is booked"))
        .unwrap();
    let moved = hub.thread(&id).unwrap().0;
    assert!(
        moved.terminal.starts_with("cooee-computer/cooee-"),
        "{moved:?}"
    );
    assert_eq!(moved.folder.as_deref(), Some(Path::new(THERE)));
    assert_eq!(
        Store::open(&dir.join("data"))
            .unwrap()
            .load(&id)
            .unwrap()
            .folder,
        moved.folder
    );
}

#[test]
fn a_chat_that_fell_back_to_an_agent_the_computer_lacks_stays_on_this_mac() {
    let server = shed_with_a_computer();
    let (dir, hub) = opened("away-fallback", &server);
    let id = start(&hub, &scout()).id;
    "codex-acp".clone_into(&mut lock(&hub.live(&id).unwrap()).meta.agent);
    turn_on(&dir);
    hub.renew(&id, &scout(), Some("so far")).unwrap();
    let run = last(&server, Method::Run).unwrap();
    assert_eq!(
        (&run["acp"], &run["machine"]),
        (&json!("codex-acp"), &json!(null))
    );
    assert_eq!(machine(&hub.thread(&id).unwrap().0.terminal), None);
    let codex = hub.create("codex-acp", Path::new(""), "hello", "r2", &scout());
    let codex = hub.thread(&codex.unwrap()).unwrap().0;
    assert_eq!(machine(&codex.terminal), None);

    "claude-acp".clone_into(&mut lock(&hub.live(&id).unwrap()).meta.agent);
    hub.renew(&id, &scout(), Some("so far")).unwrap();
    let back = hub.thread(&id).unwrap().0;
    assert_eq!(machine(&back.terminal), Some("cooee-computer"));
}

#[test]
fn a_bot_on_the_computer_sends_a_file_from_there_and_never_one_of_this_mac() {
    let server = shed_with_a_computer();
    let (dir, hub) = opened("away-file", &server);
    let secret = dir.join("secret.txt");
    fs::write(&secret, "of this Mac").unwrap();
    let send = |id: &str, path: &str| {
        let token = cooee_core::mcp::token(&hub.areas.grants.mcp_key, id);
        let file = FileSend {
            name: "plan.txt".to_owned(),
            path: path.to_owned(),
            ..FileSend::default()
        };
        hub.send_file((id, &token), file)
    };
    let here = start(&hub, &scout()).id;
    assert!(send(&here, &secret.display().to_string()).is_err());

    turn_on(&dir);
    let there = hub
        .create("claude-acp", Path::new(""), "hello", "r2", &scout())
        .unwrap();
    let whole = vec![b'x'; super::PART + 5];
    server.handle(Method::Exec, move |_, p| {
        let ask: ExecParams = serde_json::from_value(p).unwrap();
        assert_eq!(ask.cmd[4], "/home/bot/plan.txt");
        let from: usize = ask.cmd[5].trim_start_matches('+').parse().unwrap();
        let part = whole.iter().skip(from - 1).take(super::PART);
        Ok(json!(ExecResult {
            stdout: part.copied().collect(),
            ..ExecResult::default()
        }))
    });
    send(&there, "~/plan.txt").unwrap();
    let live = hub.live(&there).unwrap();
    let shown = lock(&live).chat.items.last().unwrap().body.clone();
    assert!(
        matches!(&shown, Body::File(f) if f.size == 4_194_309),
        "{shown:?}"
    );
    server.answer(
        Method::Exec,
        json!(ExecResult {
            code: 1,
            stderr: b"gone.txt isn't a file\n".to_vec(),
            ..ExecResult::default()
        }),
    );
    let why = send(&there, "gone.txt").unwrap_err().to_string();
    assert!(why.contains("gone.txt isn't a file"), "{why}");
}

#[test]
fn a_computer_shed_cannot_reach_is_said_in_plain_words() {
    let server = shed_with_a_computer();
    let (dir, hub) = opened("away-off", &server);
    turn_on(&dir);
    let no_link = RpcError::new(ErrorCode::NoLink, "cooee-computer is offline");
    server.fail(Method::Exec, no_link);
    let ask = || hub.create("claude-acp", Path::new(""), "hello", "r1", &scout());
    let why = ask().unwrap_err().to_string();
    assert!(why.contains("computer is off or still starting"), "{why}");
    assert_eq!(last(&server, Method::Run), None);
    assert!(hub.list().is_empty(), "a chat with no agent was left");
    let kept = fs::read_dir(dir.join("data/threads")).unwrap().flatten();
    let kept: Vec<_> = kept.map(|f| f.file_name()).collect();
    assert!(kept.is_empty(), "{kept:?}");

    server.answer(Method::Exec, json!(ExecResult::default()));
    let id = ask().unwrap();
    assert_eq!(hub.thread(&id).unwrap().0.folder.unwrap(), Path::new(THERE));
    assert!(last(&server, Method::Run).is_some());

    until(|| hub.thread(&id).unwrap().1.state == "working");
    off::unlink(&server);
    let up = Upload {
        name: "photo.png".to_owned(),
        data: b"x".to_vec(),
    };
    let up = [up];
    for (n, state) in ["done", "ended"].into_iter().enumerate() {
        for (m, files) in [&[][..], &up[..]].into_iter().enumerate() {
            state.clone_into(&mut lock(&hub.live(&id).unwrap()).chat.turn.state);
            let sent = hub.send(&id, "look", &format!("s{n}{m}"), files, None);
            let why = sent.unwrap_err();
            assert!(matches!(&why, HubError::Shed(_)), "tried again: {why:?}");
            let why = why.to_string();
            assert!(why.contains("computer is off or still starting"), "{why}");
        }
    }
}
