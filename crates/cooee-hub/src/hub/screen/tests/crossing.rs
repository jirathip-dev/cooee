use std::{fs, sync::mpsc, thread, time::Duration};

use cooee_core::{Body, Item, Screen, api::Step, shed_proto::Method};

use super::{
    super::{CLOSED, take::MOVED_ON},
    Desk, HAND, OPEN, lock,
};
use crate::hub::HubError;

pub(super) const SLOW: &str = "touch \"${0%ssh}asked\"; sleep 0.3; echo ready; exec cat >/dev/null";

impl Desk {
    pub(super) fn is_asked(&self) {
        while !self.dir.join("asked").exists() {
            thread::yield_now();
        }
    }
}

#[test]
fn a_chat_is_the_owners_only_while_they_hold_its_screen_however_calls_cross() {
    let desk = Desk::new("screen-cross");
    let (hub, id) = (&desk.hub, &desk.chat.id);
    desk.state(1, "working");
    desk.uses(2, OPEN);
    thread::scope(|s| {
        let take = || (0..25).for_each(|_| hub.take_screen(id).unwrap());
        let takes = [s.spawn(take), s.spawn(take)];
        while takes.iter().any(|t| !t.is_finished()) {
            s.spawn(|| hub.done_screen(id).unwrap());
            s.spawn(|| drop(hub.use_screen(id, &[Step::Down])));
            hub.lost_screen();
            let _alone = lock(&hub.areas.screen.moves);
            assert_eq!(desk.screen() == Some(Screen::Yours), desk.holds());
        }
    });
    hub.done_screen(id).unwrap();
    assert_eq!((desk.screen(), desk.holds()), (Some(Screen::Live), false));
    let items = lock(&hub.live(id).unwrap()).chat.items.clone();
    let lost = |i: &&Item| matches!(&i.body, Body::Note { .. });
    assert_eq!(items.iter().filter(lost).count(), 0, "none was lost");
}

#[test]
fn done_waits_for_a_take_that_is_only_half_done() {
    let desk = Desk::new("screen-half");
    let (hub, id) = (&desk.hub, &desk.chat.id);
    desk.state(1, "working");
    desk.uses(2, OPEN);
    desk.server.hold(Method::Send, None);
    thread::scope(|s| {
        s.spawn(|| hub.take_screen(id).unwrap());
        while desk.cancels() == 0 {
            thread::yield_now();
        }
        let (done, is_done) = mpsc::channel();
        s.spawn(move || done.send(hub.done_screen(id).is_ok()));
        let early = is_done.recv_timeout(Duration::from_millis(100));
        assert!(early.is_err(), "it is not the owner's yet");
        desk.server.release(Method::Send, None);
        assert!(is_done.recv().unwrap());
    });
    assert_eq!((desk.screen(), desk.holds()), (Some(Screen::Live), false));
}

#[test]
fn a_chat_that_closes_while_its_screen_is_being_taken_keeps_nothing() {
    let desk = Desk::new("screen-close");
    let (hub, id) = (&desk.hub, &desk.chat.id);
    desk.state(1, "working");
    desk.uses(2, OPEN);
    desk.is_ssh(SLOW);
    thread::scope(|s| {
        let take = s.spawn(|| hub.take_screen(id));
        desk.is_asked();
        hub.close(id).unwrap();
        let taken = take.join().unwrap();
        assert!(matches!(&taken, Err(HubError::Refused(w)) if w == CLOSED));
    });
    assert_eq!((desk.screen(), desk.holds()), (None, false));
}

#[test]
fn a_take_that_comes_late_leaves_a_newer_turn_alone() {
    let desk = Desk::new("screen-late");
    let (hub, id) = (&desk.hub, &desk.chat.id);
    let take_while = |meanwhile: &dyn Fn()| {
        fs::remove_file(desk.dir.join("asked")).ok();
        thread::scope(|s| {
            let take = s.spawn(|| hub.take_screen(id));
            desk.is_asked();
            meanwhile();
            take.join().unwrap()
        })
    };
    let refused = |taken: Result<(), HubError>, why: &str| {
        assert!(matches!(&taken, Err(HubError::Refused(w)) if w == why));
        assert_eq!((desk.cancels(), desk.holds()), (0, false));
        assert_ne!(desk.screen(), Some(Screen::Yours));
    };
    desk.is_ssh(SLOW);
    desk.state(1, "working");
    desk.uses(2, OPEN);
    refused(take_while(&|| desk.state(3, "done")), CLOSED);

    desk.state(4, "working");
    let newer = || {
        desk.state(5, "done");
        assert!(hub.send(id, "now this", "r2", &[], None).is_err());
        let other = Body::You {
            text: "now this".to_owned(),
            random_id: "r3".to_owned(),
            files: Vec::new(),
            routine: None,
            via: None,
            aside: false,
        };
        lock(&hub.live(id).unwrap()).chat.push(1, 0, other);
        desk.state(6, "working");
        desk.uses(7, OPEN);
    };
    refused(take_while(&newer), MOVED_ON);
    assert_eq!(desk.screen(), Some(Screen::Live), "it works on");

    let asks = || {
        desk.uses(8, HAND);
        desk.state(9, "done");
    };
    take_while(&asks).unwrap();
    assert_eq!(desk.screen(), Some(Screen::Yours), "the same turn asked");
    assert_eq!(desk.cancels(), 0, "it already waits");
    hub.done_screen(id).unwrap();
}
