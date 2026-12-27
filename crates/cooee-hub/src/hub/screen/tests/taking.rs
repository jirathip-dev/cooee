use std::{fs, sync::mpsc, thread, time::Duration};

use cooee_core::{
    Body, Queued, Screen,
    api::Step,
    shed_proto::{ErrorCode, Method, RpcError},
};

use super::{
    super::{NOT_YOURS, TAKING, With, take::STILL},
    Desk, HAND, OPEN,
    crossing::SLOW,
    lock,
};
use crate::hub::HubError;

const BUSY: &str = r#"touch "${0%ssh}asked"
while [ ! -e "${0%ssh}go" ]; do sleep 0.01; done
echo that bot is still busy >&2
exit 1"#;

fn refused<T>(done: Result<T, HubError>, why: &str) {
    let said = done.err().map(|e| e.to_string());
    assert_eq!(said.as_deref(), Some(why));
}

impl Desk {
    pub(super) fn takes_no_input(&self) {
        refused(self.hub.use_screen(&self.chat.id, &[Step::Down]), NOT_YOURS);
        assert_ne!(self.screen(), Some(Screen::Yours));
    }

    fn got_no_input(&self) {
        let seen = fs::read_to_string(self.dir.join("seen")).unwrap_or_default();
        assert!(!seen.contains("down"), "{seen}");
        assert!(!self.holds());
        assert_eq!(self.with(), With::Bot);
    }

    fn with(&self) -> With {
        lock(&self.hub.live(&self.chat.id).unwrap()).screen_with
    }

    pub(super) fn sends(&self) -> Vec<String> {
        let seen = self.server.seen().into_iter();
        let sends = seen.filter(|(m, _)| *m == Method::Send);
        sends.map(|(_, p)| p["text"].to_string()).collect()
    }

    pub(super) fn is_sending(&self, what: &str) {
        while !self.sends().iter().any(|s| s.contains(what)) {
            thread::yield_now();
        }
    }
}

#[test]
fn what_is_on_its_way_arrives_first_and_its_turn_is_the_one_that_stops() {
    let desk = Desk::new("taking-late");
    let (hub, id) = (&desk.hub, &desk.chat.id);
    desk.is_ssh(SLOW);
    desk.uses(1, HAND);
    desk.state(2, "done");
    assert_eq!(desk.screen(), Some(Screen::Asks));
    desk.server.hold(Method::Send, None);
    thread::scope(|s| {
        let send = s.spawn(|| hub.send(id, "now this", "r2", &[], None));
        desk.is_sending("now this");
        let (done, is_done) = mpsc::channel();
        s.spawn(move || done.send(hub.take_screen(id)));
        while desk.with() == With::Bot {
            thread::yield_now();
        }
        desk.takes_no_input();
        desk.state(3, "working");
        desk.uses(4, OPEN);
        let early = is_done.recv_timeout(Duration::from_millis(100));
        assert!(early.is_err());
        assert!(!desk.dir.join("asked").exists(), "it waits");
        desk.server.release(Method::Send, None);
        send.join().unwrap().unwrap();
        is_done.recv().unwrap().unwrap();
    });
    assert_eq!(desk.screen(), Some(Screen::Yours));
    assert_eq!(desk.sent(), ["hello", "now this"]);
    assert_eq!(desk.cancels(), 1);
    assert!(desk.sends().last().unwrap().contains("cancel"));
}

#[test]
fn a_message_that_stays_on_its_way_leaves_the_screen_with_the_bot() {
    let desk = Desk::new("taking-stuck");
    let (hub, id) = (&desk.hub, &desk.chat.id);
    let short = Duration::from_millis(50);
    hub.areas.screen.delivery.set(short).unwrap();
    desk.is_ssh(SLOW);
    desk.state(1, "working");
    desk.uses(2, OPEN);
    desk.server.hold(Method::Send, None);
    thread::scope(|s| {
        let steer = s.spawn(|| desk.steers("hurry"));
        desk.is_sending("hurry");
        refused(hub.take_screen(id), STILL);
        desk.server.release(Method::Send, None);
        steer.join().unwrap();
    });
    assert_eq!(desk.cancels(), 0);
    assert!(!desk.dir.join("asked").exists());
    assert_eq!(desk.screen(), Some(Screen::Live));
    desk.got_no_input();
}

#[test]
fn a_take_the_computer_refuses_lets_nothing_in_and_what_waited_goes_once() {
    let desk = Desk::new("taking-busy");
    let (hub, id) = (&desk.hub, &desk.chat.id);
    desk.is_ssh(BUSY);
    desk.uses(1, HAND);
    desk.state(2, "done");
    thread::scope(|s| {
        let take = s.spawn(|| hub.take_screen(id));
        desk.is_asked();
        desk.takes_no_input();
        refused(hub.send(id, "wait", "r2", &[], None), TAKING);
        let queue = hub.queue(id, "also this", "r3", &[], None);
        assert_eq!(queue.unwrap().len(), 1);
        hub.send_waiting(super::now());
        assert_eq!(desk.sent(), ["hello"]);
        fs::write(desk.dir.join("go"), "").unwrap();
        refused(take.join().unwrap(), STILL);
    });
    hub.send_waiting(super::now());
    assert_eq!(desk.sent(), ["hello", "also this"]);
    assert_eq!((desk.waiting(), desk.cancels()), (0, 0));
    desk.got_no_input();
}

#[test]
fn a_take_that_cannot_stop_the_bot_lets_nothing_in() {
    let desk = Desk::new("taking-unstopped");
    let (hub, id) = (&desk.hub, &desk.chat.id);
    desk.state(1, "working");
    desk.uses(2, OPEN);
    desk.server.hold(Method::Send, None);
    thread::scope(|s| {
        let take = s.spawn(|| hub.take_screen(id));
        while desk.cancels() == 0 {
            thread::yield_now();
        }
        desk.takes_no_input();
        let down = RpcError::new(ErrorCode::NoLink, "link down");
        desk.server.fail(Method::Send, down);
        desk.server.release(Method::Send, None);
        assert!(take.join().unwrap().is_err());
    });
    desk.takes_no_input();
    assert_eq!(desk.screen(), Some(Screen::Live));
    desk.got_no_input();
}

#[test]
fn nothing_new_goes_to_a_bot_whose_screen_is_taken() {
    let desk = Desk::new("taking-new");
    let live = desk.hub.live(&desk.chat.id).unwrap();
    let before = desk.sends().len();
    for (with, why) in [(With::Taking, TAKING), (With::Owner, super::super::WAITS)] {
        lock(&live).screen_with = with;
        let again = Queued {
            text: "go on".to_owned(),
            random_id: "fallback-1".to_owned(),
            ..Queued::default()
        };
        refused(desk.hub.deliver(&live, again, ""), why);
    }
    assert_eq!(desk.sends().len(), before);
    let items = lock(&live).chat.items.clone();
    let yours = items.iter().filter(|i| matches!(i.body, Body::You { .. }));
    assert_eq!(yours.count(), 1);
}
