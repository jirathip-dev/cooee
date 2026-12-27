use std::{sync::mpsc, thread, time::Duration};

use cooee_core::{
    Screen,
    shed_proto::{EventKind, Method},
};
use serde_json::Value;

use super::{Desk, HAND, lock};
use crate::hub::{HubError, Recipe};

const ASK: &str = "continue in a fresh session";

impl Desk {
    fn turns(&self, seq: u64, prompt: &str) {
        let turn = EventKind::Turn {
            prompt: prompt.to_owned(),
            agent: Vec::new(),
        };
        self.says(seq, turn);
    }

    fn asked_long_ago(name: &str) -> Self {
        let desk = Self::new(name);
        desk.turns(1, "hello");
        desk.uses(2, HAND);
        desk.state(3, "done");
        let live = desk.hub.live(&desk.chat.id).unwrap();
        lock(&live).chat.items.iter_mut().for_each(|i| i.at = 1);
        assert!(desk.hub.fresh_due(&desk.chat.id));
        assert_eq!(desk.screen(), Some(Screen::Asks));
        desk
    }

    fn last_prompt(&self) -> String {
        let seen = self.server.seen();
        let last = seen.iter().rfind(|(m, _)| *m == Method::Send).unwrap();
        let line = last.1["text"].as_str().unwrap();
        let sent: Value = serde_json::from_str(line.trim_start_matches('\u{1e}')).unwrap();
        sent["prompt"].as_str().unwrap().to_owned()
    }

    fn keeps_its_session<T>(&self, fresh: &Result<T, HubError>) {
        assert!(matches!(fresh, Err(HubError::Refused(_))));
        assert_eq!(self.screen(), Some(Screen::Yours));
        let now = self.hub.thread(&self.chat.id).unwrap().0;
        assert_eq!(now.terminal, self.chat.terminal);
        assert!(!self.hub.fresh_due(&self.chat.id), "the owner has it");
    }
}

#[test]
fn a_screen_taken_while_a_summary_is_asked_for_stops_that_turn_and_calls_it_off() {
    let desk = Desk::asked_long_ago("summing-asked");
    let (hub, id) = (&desk.hub, &desk.chat.id);
    desk.server.hold(Method::Send, None);
    thread::scope(|s| {
        let summary = s.spawn(|| hub.summarize(id));
        desk.is_sending(ASK);
        let (done, is_done) = mpsc::channel();
        s.spawn(move || done.send(hub.take_screen(id)));
        let early = is_done.recv_timeout(Duration::from_millis(100));
        assert!(early.is_err(), "it waits for what is on its way");
        desk.takes_no_input();
        desk.state(4, "working");
        desk.server.release(Method::Send, None);
        is_done.recv().unwrap().unwrap();
        desk.keeps_its_session(&summary.join().unwrap());
    });
    assert_eq!(desk.cancels(), 1);
}

#[test]
fn a_screen_taken_after_the_summary_keeps_the_session_it_was_taken_from() {
    let desk = Desk::asked_long_ago("summing-said");
    let (hub, id) = (&desk.hub, &desk.chat.id);
    let summary = thread::scope(|s| {
        let summary = s.spawn(|| hub.summarize(id));
        desk.is_sending(ASK);
        desk.state(4, "working");
        desk.turns(5, &desk.last_prompt());
        let reply = EventKind::Reply {
            text: "Book the hotel".to_owned(),
            stop_reason: "end_turn".to_owned(),
        };
        desk.says(6, reply);
        desk.state(7, "done");
        summary.join().unwrap().unwrap()
    });
    hub.take_screen(id).unwrap();
    desk.keeps_its_session(&hub.renew(id, &Recipe::default(), Some(&summary)));
}
