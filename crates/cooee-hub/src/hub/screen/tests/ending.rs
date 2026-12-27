use std::{fs, thread};

use cooee_core::{Body, Queued, Screen};

use super::{
    super::{DONE, LOST},
    Desk, HAND, OPEN, lock, now,
};

impl Desk {
    fn answers_a_card(&self, card: u64) {
        let answer = |l: &_| {
            Ok(Queued {
                acted: Some(card),
                ..self.hub.take(l, "the first one", "r9", &[])?
            })
        };
        self.hub.enqueue(&self.chat.id, "r9", answer).unwrap();
    }

    fn turn_from(&self) -> u64 {
        lock(&self.hub.live(&self.chat.id).unwrap()).meta.turn_from
    }
}

#[test]
fn a_hand_over_asks_no_more_once_a_cards_answer_started_the_next_turn() {
    let desk = Desk::new("ending-card");
    desk.state(1, "working");
    desk.answers_a_card(1);
    desk.uses(2, HAND);
    assert_eq!(desk.screen(), Some(Screen::Asks));
    desk.state(3, "done");
    desk.hub.send_waiting(now());
    assert_eq!(
        (desk.waiting(), desk.sent().len()),
        (0, 1),
        "no line of its own"
    );
    assert_eq!(desk.screen(), None, "the owner answered");
    desk.state(4, "working");
    assert_eq!(desk.screen(), None, "the next turn uses no screen yet");
    assert!(desk.hub.take_screen(&desk.chat.id).is_err());
    desk.uses(5, OPEN);
    assert_eq!(desk.screen(), Some(Screen::Live));
    desk.state(6, "done");
    assert_eq!(desk.screen(), None);
    let kept = desk.hub.store.load(&desk.chat.id).unwrap();
    assert_eq!(
        kept.turn_from,
        desk.turn_from(),
        "also when cooee starts again"
    );
    assert_ne!(kept.turn_from, 0);
}

#[test]
fn done_on_a_screen_that_is_gone_tells_the_owner_and_not_the_bot() {
    let desk = Desk::new("ending-gone");
    let id = &desk.chat.id;
    fs::write(desk.dir.join("ssh"), "#!/bin/sh\necho ready\n").unwrap();
    desk.uses(1, HAND);
    desk.state(2, "done");
    desk.hub.take_screen(id).unwrap();
    let held = desk.hub.areas.screen.holder().unwrap();
    while !lock(&held.hold).as_mut().unwrap().lost() {
        thread::yield_now();
    }
    drop(held);
    desk.hub.done_screen(id).unwrap();
    assert_eq!(desk.sent(), ["hello"], "{DONE}");
    assert!(!desk.holds());
    let live = desk.hub.live(id).unwrap();
    let items = lock(&live).chat.items.clone();
    let told = |b: &Body| matches!(b, Body::Note { text } if text == LOST);
    assert_eq!(items.iter().filter(|i| told(&i.body)).count(), 1);
    desk.hub.done_screen(id).unwrap();
    assert_eq!(desk.sent(), ["hello"], "once is enough");
}
