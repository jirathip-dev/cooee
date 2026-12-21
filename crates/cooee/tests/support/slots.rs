//! How many servers this test process runs at once. Each in-process server, with the fake shed it talks to, holds
//! about [`FILES_PER_SERVER`] open files in this process, so under a low open-files limit (launchd's default soft
//! limit is 256, and drover's timing runs of the suite inherit it) the tests take turns for a [`Slot`] rather than
//! fail with "Too many open files". Under a usual limit every test gets one at once.

use std::{
    process::Command,
    sync::{Condvar, Mutex, OnceLock, PoisonError},
    time::Duration,
};

/// Open files one in-process server and its fake shed hold at most (about 40 measured, with headroom).
const FILES_PER_SERVER: usize = 48;

/// Open files left for the rest of the test process: the harness, clients, children's pipes.
const RESERVED: usize = 64;

/// How long a test waits for another's server to end before it fails rather than hangs the suite.
const WAIT: Duration = Duration::from_mins(10);

/// One in-process server's share of the open-files limit, given back when dropped.
pub struct Slot(());

struct Gate {
    free: Mutex<usize>,
    freed: Condvar,
}

fn gate() -> &'static Gate {
    static GATE: OnceLock<Gate> = OnceLock::new();
    GATE.get_or_init(|| Gate {
        free: Mutex::new(slots(open_files_limit())),
        freed: Condvar::new(),
    })
}

/// The servers `limit` open files hold at once (at least one).
fn slots(limit: usize) -> usize {
    (limit.saturating_sub(RESERVED) / FILES_PER_SERVER).max(1)
}

/// This process's soft open-files limit, as `ulimit -n` reads it in a child (which inherits it); 256 if unread.
fn open_files_limit() -> usize {
    let out = Command::new("sh").args(["-c", "ulimit -n"]).output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    match text.as_deref() {
        Ok("unlimited") => usize::MAX,
        Ok(n) => n.parse().unwrap_or(256),
        Err(_) => 256,
    }
}

impl Slot {
    /// A slot for one more server, once the limit has room for it.
    pub fn take() -> Self {
        let gate = gate();
        let free = gate.free.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut free, waited) = gate
            .freed
            .wait_timeout_while(free, WAIT, |free| *free == 0)
            .unwrap_or_else(PoisonError::into_inner);
        assert!(
            !waited.timed_out(),
            "no other test's server ended within {WAIT:?}"
        );
        *free -= 1;
        Self(())
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let gate = gate();
        *gate.free.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        gate.freed.notify_one();
    }
}

#[test]
fn a_low_open_files_limit_runs_fewer_servers_at_once_but_always_one() {
    assert_eq!(slots(256), 4);
    assert_eq!(slots(64), 1);
    assert_eq!(slots(0), 1);
    assert!(slots(usize::MAX) > 1_000);
}
