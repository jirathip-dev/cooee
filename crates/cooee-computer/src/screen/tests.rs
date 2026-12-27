use std::{
    env, fs,
    path::{Path, PathBuf},
    process, thread,
    time::Duration,
};

use super::{Hold, Missed, Picture, SILENT, WAITS, Waits, way};
use crate::{Place, scratch::owned};

fn sh(script: &str) -> Vec<String> {
    vec!["-c".to_owned(), script.to_owned()]
}

#[test]
fn the_way_in_names_the_bot_and_never_asks_anything() {
    let place = Place::new(Path::new("/data"), "trial");
    let words = way(&place, "scout", "watch");
    assert_eq!(words[..2], ["-F", "/data/computer/ssh_config"]);
    assert!(words.contains(&"BatchMode=yes".to_owned()));
    let end = ["cooee-computer-trial", "cooee-screen", "scout", "watch"];
    assert!(words.ends_with(&end.map(str::to_owned)), "{words:?}");
}

#[tokio::test]
async fn pictures_arrive_one_at_a_time_and_end_with_the_window() {
    let two = r"printf '\377\330one\377\331\377\330tw'; printf 'o\377\331\377\330cut'";
    let mut picture = Picture::of(Path::new("/bin/sh"), &sh(two)).unwrap();
    assert_eq!(picture.next().await.unwrap(), b"\xFF\xD8one\xFF\xD9");
    assert_eq!(picture.next().await.unwrap(), b"\xFF\xD8two\xFF\xD9");
    assert_eq!(picture.next().await, None, "half a picture isn't one");
}

fn scratch(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("cooee-{name}-{}", process::id()));
    fs::create_dir_all(&dir).unwrap();
    owned(dir)
}

fn held(script: &str) -> Result<Hold, String> {
    Hold::of(Path::new("/bin/sh"), &sh(script), WAITS)
}

const READY: &str = "echo ready; while read -r a; do";

#[test]
fn a_hold_starts_once_the_window_is_taken_and_says_why_it_could_not() {
    let once = "echo ready; read -r a; [ \"$a\" = '[1]' ] && echo done";
    let mut hold = held(once).unwrap();
    assert!(!hold.lost());
    hold.put("[1]").unwrap();
    assert_eq!(hold.put("[2]"), Err(Missed::Lost));
    assert!(hold.child.wait().unwrap().success(), "it got the steps");
    assert!(hold.lost());

    let refused = held("echo no window open >&2; exit 1");
    assert_eq!(refused.err().unwrap(), "no window open");
}

#[test]
fn steps_count_only_once_they_are_done_and_say_why_they_were_not() {
    let dir = scratch("screen-steps");
    let seen = dir.join("seen");
    let slow = format!(
        "{READY} sleep 0.1; echo $a >>'{}'; [ $a = 1 ] && echo done || echo in the way; done",
        seen.display()
    );
    let mut hold = held(&slow).unwrap();
    hold.put("1").unwrap();
    assert_eq!(fs::read_to_string(&seen).unwrap(), "1\n");
    let blocked = Missed::Blocked("in the way".to_owned());
    assert_eq!(hold.put("2"), Err(blocked));
}

#[test]
fn a_hold_ends_only_after_the_other_side_finished_and_let_go() {
    let dir = scratch("screen-parting");
    let left = dir.join("left");
    let slow = format!(
        "{READY} echo done; done; sleep 0.2; echo let go >'{}'",
        left.display()
    );
    let mut hold = held(&slow).unwrap();
    hold.put("1").unwrap();
    drop(hold);
    assert_eq!(fs::read_to_string(&left).unwrap(), "let go\n");
}

#[test]
fn a_helper_that_never_answers_holds_nobody_up() {
    let soon = |start, step, parting| Waits {
        start: Duration::from_millis(start),
        step: Duration::from_millis(step),
        parting: Duration::from_millis(parting),
    };
    let of = |script, waits| Hold::of(Path::new("/bin/sh"), &sh(script), waits);
    let never = of("exec sleep 600", soon(100, 600_000, 600_000));
    assert_eq!(never.err().unwrap(), SILENT);
    let mute = of("exec >&-; exec sleep 600", soon(600_000, 600_000, 100));
    assert_eq!(mute.err().unwrap(), SILENT);

    let mut hold = of("echo ready; exec sleep 600", soon(600_000, 100, 600_000)).unwrap();
    assert!(!hold.lost());
    let more_than_a_pipe_holds = "x".repeat(1 << 20);
    assert_eq!(hold.put(&more_than_a_pipe_holds), Err(Missed::Lost));
    assert!(hold.lost(), "its child is gone");
    assert_eq!(hold.put("1"), Err(Missed::Lost));
    drop(hold);

    let stays = of("echo ready; exec sleep 600", soon(600_000, 600_000, 100)).unwrap();
    drop(stays);
}

#[test]
fn a_hold_is_lost_when_the_other_side_ends_without_a_word() {
    let mut hold = held("echo ready; exit 1").unwrap();
    while !hold.lost() {
        thread::yield_now();
    }
    assert_eq!(hold.put("1"), Err(Missed::Lost));
}
