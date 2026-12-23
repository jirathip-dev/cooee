//! A script routine's run (#691): its command under a time limit, its output posted, or its failure waking the agent.

use std::{
    io::Read,
    os::unix::process::CommandExt,
    process::{ChildStdout, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Receiver},
    },
    time::Duration,
};

use super::{Host, Runner, alert};
use crate::{
    Body, clock,
    routines::{Mode, Outcome, Place, Routine, Script, Skip},
};

const LIMIT: Duration = Duration::from_secs(30);

const CAP: usize = 4000;

/// How long a run waits, once its command has ended, for output something it left running still holds open.
const GRACE: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub(super) struct Ran {
    ok: bool,
    said: String,
}

/// Reads `out` on its own thread, keeping its first bytes in the buffer it returns and saying when it closed.
fn read(mut out: Option<ChildStdout>) -> (Arc<Mutex<Vec<u8>>>, Receiver<()>) {
    let (said, (tx, rx)) = (Arc::<Mutex<Vec<u8>>>::default(), mpsc::channel());
    let buf = Arc::clone(&said);
    std::thread::spawn(move || {
        let mut chunk = [0_u8; 8192];
        while let Some(n) = out.as_mut().and_then(|o| o.read(&mut chunk).ok()) {
            if n == 0 {
                break;
            }
            let mut b = buf.lock().unwrap_or_else(PoisonError::into_inner);
            let room = (CAP * 4 + 1).saturating_sub(b.len()).min(n);
            b.extend_from_slice(chunk.get(..room).unwrap_or_default());
        }
        tx.send(()).ok();
    });
    (said, rx)
}

pub(super) fn exec(cmd: &str, limit: Duration) -> Result<Ran, String> {
    let mut child = crate::runner::command("sh")
        .arg("-c")
        .arg(format!("exec 2>&1\n{cmd}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|e| format!("sh: {e}"))?;
    let (said, done) = read(child.stdout.take());
    let deadline = clock::instant() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if clock::instant() < deadline => clock::sleep(Duration::from_millis(20)),
            _ => {
                crate::group::signal(&mut child, "-KILL");
                child.kill().ok();
                child.wait().ok();
                break None;
            }
        }
    };
    // Something the script left running (`daemon &`) can hold its output open long after it ends: the run waits a
    // moment for the rest, then goes on with what it has, so it never holds the runner (and every tick) past its end.
    done.recv_timeout(GRACE).ok();
    let text =
        String::from_utf8_lossy(&said.lock().unwrap_or_else(PoisonError::into_inner)).into_owned();
    let mut out: String = text.trim().chars().take(CAP).collect();
    if text.trim().chars().nth(CAP).is_some() {
        out.push('…');
    }
    let head = match status.map(|s| s.code()) {
        Some(Some(0)) => String::new(),
        Some(Some(n)) => format!("exit {n}\n"),
        Some(None) => "killed by a signal\n".to_owned(),
        None => format!("timed out after {limit:?}\n"),
    };
    Ok(Ran {
        ok: head.is_empty(),
        said: head + &out,
    })
}

impl<H: Host> Runner<H> {
    pub(super) fn script(&self, r: &Routine, s: &Script, key: &str) -> Outcome {
        let ran = match exec(&s.run, LIMIT) {
            Ok(ran) => ran,
            Err(why) => return Outcome::Failed { why },
        };
        let thread = match &r.place {
            Place::Chat { thread } => thread.clone(),
            Place::NewThread { .. } => r.made_in.clone(),
        };
        match (s.mode, ran.ok) {
            (Mode::Wake, true) => Outcome::Skipped { why: Skip::Quiet },
            (Mode::Wake, false) => match self.admit_wake(r, super::now()) {
                Ok(()) => self.prompt(r, &ran.said, key),
                Err(why) => Outcome::Skipped { why },
            },
            (Mode::Post, ok) => {
                let text = format!("⟳ {}: {}", r.name, ran.said);
                if let Err(why) = self.hub.say(&thread, Body::Note { text }) {
                    return Outcome::Failed { why };
                }
                if !ok {
                    let title = format!("Routine {} failed", r.name);
                    let body = ran.said.lines().next().unwrap_or_default().to_owned();
                    self.hub
                        .alert(&alert(title, body, &r.id, format!("/t/{thread}")));
                }
                Outcome::Ran { thread }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::clock;

    use super::exec;

    #[test]
    fn a_command_says_its_exit_and_capped_output() {
        let ok = exec("echo fine; echo also >&2", Duration::from_secs(5)).unwrap();
        assert_eq!((ok.ok, ok.said.as_str()), (true, "fine\nalso"));
        let bad = exec("echo broke; exit 3", Duration::from_secs(5)).unwrap();
        assert_eq!((bad.ok, bad.said.as_str()), (false, "exit 3\nbroke"));
        let long = exec("printf '%020000d' 0", Duration::from_secs(5)).unwrap();
        assert_eq!(long.said.chars().count(), super::CAP + 1);
        assert!(long.said.ends_with('…'));
    }

    #[test]
    fn the_timeout_kills_the_command_and_what_it_started() {
        let started = clock::instant();
        let hung = exec(
            "sleep 600 & echo started; sleep 600",
            Duration::from_millis(300),
        )
        .unwrap();
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(
            (hung.ok, hung.said.as_str()),
            (false, "timed out after 300ms\nstarted")
        );
    }

    #[test]
    fn a_command_that_leaves_a_child_running_ends_when_it_does() {
        let started = clock::instant();
        let ran = exec("sleep 8 & echo started", Duration::from_secs(30)).unwrap();
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the child's open output doesn't hold the run: {:?}",
            started.elapsed()
        );
        assert_eq!((ran.ok, ran.said.as_str()), (true, "started"));
    }
}
