use std::sync::mpsc;

use super::*;

const SOON: Duration = Duration::from_secs(5);

#[test]
fn stopping_cooee_does_not_wait_for_a_build() {
    let (release, held) = mpsc::channel::<()>();
    let (begun, begins) = mpsc::channel();
    let (gone, ends) = mpsc::channel();
    let server = thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread().build().unwrap();
        runtime.spawn(aside(move || {
            begun.send(()).unwrap();
            held.recv().ok();
        }));
        begins.recv_timeout(SOON).unwrap();
        drop(runtime);
        gone.send(()).unwrap();
    });
    let ended = ends.recv_timeout(SOON);
    drop(release);
    server.join().unwrap();
    assert!(ended.is_ok(), "the runtime waited for the build");
}

#[tokio::test]
async fn work_set_aside_gives_back_its_result() {
    assert_eq!(aside(|| 7).await, Ok(7));
}

#[tokio::test]
async fn the_link_lasts_until_the_owner_turns_it_off() {
    let looks = std::cell::Cell::new(0);
    let wanted = || {
        looks.set(looks.get() + 1);
        looks.get() < 4
    };
    let look = Duration::from_millis(100);
    assert_eq!(held(Command::new("/bin/cat"), look, wanted).await, Ok(()));
    assert_eq!(looks.get(), 4);
}

#[tokio::test]
async fn a_link_that_floods_its_errors_ends_with_a_short_reason() {
    let mut noisy = Command::new("/bin/sh");
    noisy.args([
        "-c",
        "yes noise | head -n 1400000 >&2; printf 'last\\nwords' >&2",
    ]);
    let why = held(noisy, SOON, || true).await.unwrap_err();
    assert!(why.len() < REASON + 100, "{} bytes", why.len());
    assert!(why.starts_with("its web link ended: ") && why.ends_with("noise last words"));
}
