use std::{
    io::{BufRead, BufReader, Read},
    os::unix::process::CommandExt,
    process::{Child, ChildStdout, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use cooee_core::group;

fn alive(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

fn gone(pid: &str, mut reader: BufReader<ChildStdout>) -> bool {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut sink = Vec::new();
        reader.read_to_end(&mut sink).ok();
        tx.send(()).ok();
    });
    if rx.recv_timeout(Duration::from_secs(2)).is_err() {
        return false;
    }
    for _ in 0..1000 {
        if !alive(pid) {
            return true;
        }
        thread::yield_now();
    }
    !alive(pid)
}

fn own_group(script: &str) -> (Child, String, BufReader<ChildStdout>) {
    let mut c = Command::new("sh")
        .args(["-c", script])
        .stdout(Stdio::piped())
        .process_group(0)
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(c.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    (c, line.trim().to_owned(), reader)
}

#[test]
fn a_child_in_the_callers_group_is_refused() {
    let mut c = Command::new("sleep").arg("30").spawn().unwrap();
    assert!(!group::signal(&mut c, "-TERM"), "signalled our own group");
    assert!(alive(&c.id().to_string()));
    c.kill().unwrap();
    c.wait().unwrap();
}

#[test]
fn a_reaped_child_is_refused() {
    let (mut c, sleeper, _reader) = own_group("sleep 30 & echo $!; exit 0");
    c.wait().unwrap();
    assert!(!group::signal(&mut c, "-TERM"), "signalled a reaped pid");
    assert!(alive(&sleeper), "the stale group was signalled");
    Command::new("kill").arg(&sleeper).status().unwrap();
}

#[test]
fn a_group_the_child_leads_is_signalled_whole() {
    let (mut c, sleeper, reader) = own_group("sleep 30 & echo $!; wait");
    assert!(group::signal(&mut c, "-TERM"));
    c.wait().unwrap();
    assert!(
        gone(&sleeper, reader),
        "pid {sleeper} outlived its group's signal"
    );
}
