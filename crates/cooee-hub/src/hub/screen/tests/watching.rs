use std::{fs, time::Duration};

use tokio::time::{sleep, timeout};

use super::{Desk, OPEN, Screen};

#[tokio::test]
async fn the_owner_sees_the_pictures_of_the_bots_own_window() {
    let desk = Desk::new("screen-watch");
    let id = &desk.chat.id;
    assert!(desk.hub.watch_screen(id).is_err(), "it uses no screen");
    let show = "#!/bin/sh\necho \"$@\" >\"$0.args\"\nprintf '\\377\\330hi\\377\\331'\n";
    fs::write(desk.dir.join("ssh"), show).unwrap();
    desk.state(1, "working");
    desk.uses(2, OPEN);
    let mut frames = desk.hub.watch_screen(id).unwrap();
    assert_eq!(
        desk.hub.next_picture(&mut frames).await.as_deref(),
        Some("/9hoaf/Z")
    );
    assert_eq!(desk.hub.next_picture(&mut frames).await, None);
    let args = fs::read_to_string(desk.dir.join("ssh.args")).unwrap();
    let end = "cooee-computer cooee-screen scout watch\n";
    assert!(args.ends_with(end), "{args}");
}

#[tokio::test]
async fn a_message_into_the_turn_keeps_the_screen_and_its_pictures() {
    let desk = Desk::new("screen-steer");
    let id = &desk.chat.id;
    desk.is_ssh("p() { printf '\\377\\330hi\\377\\331'; }; p; while [ ! -e \"${0%ssh}go\" ]; do sleep 0.01; done; p");
    desk.state(1, "working");
    desk.uses(2, OPEN);
    let mut frames = desk.hub.watch_screen(id).unwrap();
    assert!(desk.hub.next_picture(&mut frames).await.is_some());
    desk.steers("the blue one");
    assert_eq!(desk.screen(), Some(Screen::Live));
    fs::write(desk.dir.join("go"), "").unwrap();
    assert!(desk.hub.next_picture(&mut frames).await.is_some());
}

#[tokio::test(start_paused = true)]
async fn a_helper_that_shows_nothing_keeps_no_room() {
    let desk = Desk::new("screen-silent");
    let (hub, id) = (&desk.hub, &desk.chat.id);
    desk.is_ssh("exec sleep 600");
    desk.state(1, "working");
    desk.uses(2, OPEN);
    let watch = || hub.watch_screen(id);
    let mut all: Vec<_> = (0..super::super::WATCHERS)
        .map(|_| watch().unwrap())
        .collect();
    assert!(watch().is_err(), "all the room is taken");

    let mut silent = all.pop().unwrap();
    let secs = Duration::from_secs;
    let early = timeout(secs(19), hub.next_picture(&mut silent)).await;
    assert!(early.is_err(), "it may still come");
    let late = timeout(secs(21), hub.next_picture(&mut silent)).await;
    assert_eq!(late, Ok(None), "the screen is there still");
    assert_eq!(desk.screen(), Some(Screen::Live));
    drop(silent);
    all.push(watch().unwrap());

    let mut silent = all.pop().unwrap();
    let ends = async {
        sleep(Duration::from_millis(1_500)).await;
        desk.state(3, "done");
    };
    let look = timeout(secs(3), hub.next_picture(&mut silent));
    let (picture, ()) = tokio::join!(look, ends);
    assert_eq!(picture, Ok(None), "the screen is gone");
    drop(silent);
    desk.state(4, "working");
    all.push(watch().unwrap());
}
