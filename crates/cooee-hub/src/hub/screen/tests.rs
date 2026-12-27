use std::{
    fs,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use cooee_core::{
    Body, Config, Providers, Screen, Thread,
    api::Step,
    shed_proto::{ErrorCode, Event, EventKind, Method, Reported, RpcError},
};
use serde_json::{Value, json};
use shed_client::fake::Server;

use super::super::{
    away::tests::{scout, shed_with_a_computer, turn_on},
    lock, now,
    tests::{event, hub_with, scratch},
};
use crate::hub::{Hub, HubError};

mod crossing;
mod ending;
mod summing;
mod taking;
mod watching;

struct Desk {
    dir: PathBuf,
    server: Server,
    hub: Arc<Hub>,
    chat: Thread,
}

impl Desk {
    fn new(name: &str) -> Self {
        let server = shed_with_a_computer();
        let dir = scratch(name);
        let claude = Providers::new(&cooee_core::provider::defaults());
        let hub = hub_with(&dir, &server, claude, &Config::default());
        hub.listening("http://127.0.0.1:1/api/v1".to_owned());
        turn_on(&dir);
        let ssh = dir.join("ssh");
        let seen = dir.join("seen");
        let script = format!(
            "#!/bin/sh\necho ready\nwhile read -r l; do echo \"$l\" >>'{0}'; echo done; done\necho left >>'{0}'\n",
            seen.display()
        );
        fs::write(&ssh, script).unwrap();
        fs::set_permissions(&ssh, fs::Permissions::from_mode(0o755)).unwrap();
        hub.areas.screen.ssh.set(ssh).unwrap();
        let id = hub.create("claude-acp", Path::new(""), "hello", "r1", &scout());
        let chat = hub.thread(&id.unwrap()).unwrap().0;
        Self {
            dir,
            server,
            hub,
            chat,
        }
    }

    fn says(&self, seq: u64, kind: EventKind) {
        self.hub.apply(Event {
            name: self.chat.terminal.clone(),
            ..event("x", 1_000 + seq, kind)
        });
    }

    fn state(&self, seq: u64, state: &str) {
        let reported = Reported {
            state: state.to_owned(),
            ..Reported::default()
        };
        self.says(seq, EventKind::State(Box::new(reported)));
    }

    fn uses(&self, seq: u64, tool: &str) {
        self.calls(seq, seq, tool, "completed");
    }

    fn calls(&self, seq: u64, call: u64, tool: &str, status: &str) {
        let call = json!({ "event": "tool_call", "id": format!("c{call}"), "title": tool, "status": status });
        self.says(seq, serde_json::from_value(call).unwrap());
    }

    fn is_ssh(&self, script: &str) {
        fs::write(self.dir.join("ssh"), format!("#!/bin/sh\n{script}\n")).unwrap();
    }

    fn holds(&self) -> bool {
        self.hub.areas.screen.holder().is_some()
    }

    fn waiting(&self) -> usize {
        let thread = self.hub.thread(&self.chat.id).unwrap().0;
        thread.queue.len()
    }

    fn screen(&self) -> Option<Screen> {
        self.hub.thread(&self.chat.id).unwrap().1.screen
    }

    fn sent(&self) -> Vec<String> {
        let live = self.hub.live(&self.chat.id).unwrap();
        let items = lock(&live).chat.items.clone();
        let mine = items.into_iter().filter_map(|i| match i.body {
            Body::You { text, .. } => Some(text),
            _ => None,
        });
        mine.collect()
    }

    fn steers(&self, text: &str) {
        let (hub, id) = (&self.hub, &self.chat.id);
        hub.queue(id, text, text, &[], None).unwrap();
        hub.unqueue(id, text, true).unwrap();
        let items = lock(&hub.live(id).unwrap()).chat.items.clone();
        let last = items.last().map(|i| &i.body);
        assert!(matches!(last, Some(Body::You { aside: true, .. })));
    }

    fn cancels(&self) -> usize {
        let seen = self.server.seen();
        let cancel = |(m, p): &&(Method, Value)| {
            *m == Method::Send && p["text"].as_str().is_some_and(|t| t.contains("\"cancel\""))
        };
        seen.iter().filter(cancel).count()
    }
}

const OPEN: &str = "Browser: browser_open";
const HAND: &str = "Browser: browser_hand_over";

#[test]
fn a_screen_shows_only_while_the_bot_uses_it_or_asks_the_owner_to() {
    let desk = Desk::new("screen-shows");
    desk.state(1, "working");
    desk.uses(2, "browser: browser_open");
    assert_eq!(desk.screen(), None, "a server the owner added");
    desk.uses(3, OPEN);
    assert_eq!(desk.screen(), Some(Screen::Live));
    desk.state(4, "done");
    assert_eq!(desk.screen(), None);
    assert!(desk.hub.watch_screen(&desk.chat.id).is_err());
    desk.state(5, "working");
    desk.uses(6, HAND);
    desk.state(7, "done");
    assert_eq!(desk.screen(), Some(Screen::Asks));
    desk.hub
        .send(&desk.chat.id, "I did it", "r2", &[], None)
        .unwrap();
    assert_eq!(desk.screen(), None, "the owner answered");
    desk.state(8, "working");
    desk.uses(9, "mcp__Browser__browser_look");
    assert_eq!(desk.screen(), Some(Screen::Live), "by its raw name too");
}

#[test]
fn taking_the_screen_stops_the_bot_until_done_and_messages_wait() {
    let desk = Desk::new("screen-take");
    let id = &desk.chat.id;
    assert!(desk.hub.take_screen(id).is_err(), "it uses no screen");
    desk.state(1, "working");
    desk.uses(2, OPEN);
    desk.hub.take_screen(id).unwrap();
    assert_eq!(desk.screen(), Some(Screen::Yours));
    assert_eq!(desk.cancels(), 1);
    desk.hub.take_screen(id).unwrap();
    assert_eq!(desk.cancels(), 1, "it is taken once");

    desk.state(3, "done");
    assert_eq!(desk.screen(), Some(Screen::Yours));
    let sent = desk.hub.send(id, "wait", "r2", &[], None);
    assert!(matches!(&sent, Err(HubError::Refused(w)) if w.contains("Press Done")));
    let queue = desk.hub.queue(id, "then book it", "r3", &[], None);
    assert_eq!(queue.unwrap().len(), 1);
    assert_eq!(desk.sent(), ["hello"]);

    let steps = [Step::Move { x: 3, y: 4 }, Step::Down, Step::Up];
    desk.hub.use_screen(id, &steps).unwrap();
    desk.hub.done_screen(id).unwrap();
    let done = r#"[{"do":"move","x":3,"y":4},{"do":"down"},{"do":"up"}]"#;
    let seen = fs::read_to_string(desk.dir.join("seen")).unwrap();
    assert_eq!(
        seen,
        format!("{done}\nleft\n"),
        "all is done before it goes"
    );
    assert_eq!(desk.screen(), None);
    desk.state(4, "working");
    desk.state(5, "done");
    desk.hub.send_waiting(now());
    let sent = ["hello", "then book it"];
    assert_eq!(desk.sent(), sent, "what waited says enough");
    assert_eq!(desk.waiting(), 0);
    desk.hub.done_screen(id).unwrap();
    assert!(
        desk.hub.use_screen(id, &steps).is_err(),
        "it was given back"
    );
}

#[test]
fn what_waits_while_the_turn_still_ends_goes_alone_too() {
    let desk = Desk::new("screen-waits");
    let id = &desk.chat.id;
    desk.state(1, "working");
    desk.uses(2, OPEN);
    desk.hub.take_screen(id).unwrap();
    desk.hub.queue(id, "stop there", "r2", &[], None).unwrap();
    desk.hub.done_screen(id).unwrap();
    assert_eq!((desk.sent().len(), desk.waiting()), (1, 1));
    desk.state(3, "done");
    desk.hub.send_waiting(now());
    assert_eq!(desk.sent(), ["hello", "stop there"]);
    assert_eq!(desk.waiting(), 0);
}

#[test]
fn only_a_hand_over_that_worked_asks_the_owner() {
    let desk = Desk::new("screen-failed");
    for (seq, status) in [(0, "failed"), (10, "cancelled"), (20, "in_progress")] {
        desk.state(seq + 1, "working");
        desk.calls(seq + 2, seq, HAND, "in_progress");
        assert_eq!(desk.screen(), Some(Screen::Live), "not asked yet");
        desk.calls(seq + 3, seq, HAND, status);
        assert_eq!(desk.screen(), Some(Screen::Live), "{status}");
        desk.state(seq + 4, "done");
        assert_eq!(desk.screen(), None, "{status}");
        assert!(desk.hub.take_screen(&desk.chat.id).is_err());
    }
    desk.state(41, "working");
    desk.calls(42, 40, HAND, "in_progress");
    desk.calls(43, 40, HAND, "completed");
    desk.state(44, "done");
    assert_eq!(desk.screen(), Some(Screen::Asks));
}

#[test]
fn steps_that_could_not_be_done_are_told_and_the_owner_keeps_the_screen() {
    let desk = Desk::new("screen-blocked");
    let id = &desk.chat.id;
    desk.state(1, "working");
    desk.uses(2, OPEN);
    desk.is_ssh("echo that bot is still busy >&2; exit 1");
    let why = desk.hub.take_screen(id).unwrap_err().to_string();
    assert_eq!(why, super::take::STILL);
    desk.is_ssh("echo ready; while read -r l; do echo in the way; done");
    desk.hub.take_screen(id).unwrap();
    let why = desk.hub.use_screen(id, &[Step::Down]).unwrap_err();
    assert_eq!(why.to_string(), "in the way");
    assert_eq!(desk.screen(), Some(Screen::Yours));
    desk.hub.done_screen(id).unwrap();
}

#[test]
fn done_tells_the_bot_to_carry_on() {
    let desk = Desk::new("screen-done");
    desk.uses(1, HAND);
    desk.state(2, "done");
    desk.hub.take_screen(&desk.chat.id).unwrap();
    assert_eq!(desk.cancels(), 0, "it already waits");
    desk.hub.done_screen(&desk.chat.id).unwrap();
    assert_eq!(desk.sent(), ["hello", super::DONE]);
}

#[test]
fn a_screen_that_closes_under_the_owner_is_given_back_with_a_note() {
    let desk = Desk::new("screen-lost");
    let id = &desk.chat.id;
    fs::write(desk.dir.join("ssh"), "#!/bin/sh\necho ready\n").unwrap();
    desk.state(1, "working");
    desk.uses(2, OPEN);
    desk.hub.take_screen(id).unwrap();
    while desk.screen() == Some(Screen::Yours) {
        desk.hub.lost_screen();
        thread::yield_now();
    }
    assert_eq!(desk.screen(), Some(Screen::Live));
    let live = desk.hub.live(id).unwrap();
    let last = lock(&live).chat.items.last().unwrap().body.clone();
    assert!(matches!(&last, Body::Note { text } if text == super::LOST));

    let closed = "#!/bin/sh\necho 'that bot has no window open' >&2\nexit 1\n";
    fs::write(desk.dir.join("ssh"), closed).unwrap();
    let why = desk.hub.take_screen(id).unwrap_err().to_string();
    assert_eq!(why, super::CLOSED);
    assert_eq!(desk.cancels(), 1, "a failed take stops nothing");
}

#[test]
fn a_screen_is_gone_while_the_computer_is_off_and_the_chat_can_close() {
    let desk = Desk::new("screen-off");
    desk.state(1, "working");
    desk.uses(2, OPEN);
    assert_eq!(desk.screen(), Some(Screen::Live));
    for method in [Method::Get, Method::Kill, Method::Rm] {
        let down = RpcError::new(ErrorCode::NoLink, "link down");
        desk.server.fail(method, down);
    }
    desk.hub.watch(now());
    assert_eq!(desk.screen(), None);
    desk.hub.close(&desk.chat.id).unwrap();
}
