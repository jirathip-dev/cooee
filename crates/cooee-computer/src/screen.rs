#[cfg(test)]
mod tests;

use std::{
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    path::Path,
    process::{self, Child, ChildStdin, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};

use cooee_base::runner::command;
use tokio::{
    io::AsyncReadExt as _,
    process::{ChildStdout, Command},
};

use crate::{
    Place,
    tail::{REASON, Tail, one_line},
};

const LAST: [u8; 2] = [0xFF, 0xD9];
const MOST: usize = 4 << 20;
const ANSWER: u64 = 512;
const SILENT: &str = "its screen doesn't answer";

#[derive(Clone, Copy)]
struct Waits {
    start: Duration,
    step: Duration,
    parting: Duration,
}

const WAITS: Waits = Waits {
    start: Duration::from_mins(1),
    step: Duration::from_secs(30),
    parting: Duration::from_secs(10),
};

fn way(place: &Place, bot: &str, what: &str) -> Vec<String> {
    let mut args = vec!["-F".to_owned(), place.ssh_config().display().to_string()];
    for option in [
        "BatchMode=yes",
        "ConnectTimeout=10",
        "ServerAliveInterval=5",
    ] {
        args.extend(["-o".to_owned(), option.to_owned()]);
    }
    args.extend(["-T", place.name(), "cooee-screen", bot, what].map(str::to_owned));
    args
}

/// A bot's window as it changes, one JPEG at a time, until it is dropped.
pub struct Picture {
    _child: tokio::process::Child,
    from: ChildStdout,
    held: Vec<u8>,
}

impl Picture {
    /// Starts showing `bot`'s window through `ssh`; call it inside a runtime.
    pub fn open(ssh: &Path, place: &Place, bot: &str) -> io::Result<Self> {
        Self::of(ssh, &way(place, bot, "watch"))
    }

    fn of(program: &Path, args: &[String]) -> io::Result<Self> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let from = child.stdout.take();
        Ok(Self {
            from: from.ok_or_else(|| io::Error::other("no picture"))?,
            _child: child,
            held: Vec::new(),
        })
    }

    /// The next picture; none: the window closed or the computer went off.
    pub async fn next(&mut self) -> Option<Vec<u8>> {
        loop {
            let end = self.held.windows(LAST.len()).position(|w| w == LAST);
            if let Some(end) = end {
                return Some(self.held.drain(..end + LAST.len()).collect());
            }
            let read = self.from.read_buf(&mut self.held).await;
            if !matches!(read, Ok(1..)) || self.held.len() > MOST {
                return None;
            }
        }
    }
}

/// Why the owner's steps were not all done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missed {
    Lost,
    Blocked(String),
}

/// The owner's hold on a bot's window: the bot can't use it until this is dropped, which first ends what is under way.
pub struct Hold {
    child: Child,
    to: Option<Sender<String>>,
    from: Receiver<String>,
    why: Receiver<String>,
    waits: Waits,
}

impl Hold {
    /// Takes `bot`'s window for the owner through `ssh`, once the bot is done with what it does there now.
    pub fn take(ssh: &Path, place: &Place, bot: &str) -> Result<Self, String> {
        Self::of(ssh, &way(place, bot, "control"), WAITS)
    }

    fn of(program: &Path, args: &[String], waits: Waits) -> Result<Self, String> {
        let mut child = command(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let ends = child.stdin.take().zip(child.stdout.take());
        let ((to, from), errors) = ends
            .zip(child.stderr.take())
            .ok_or("its screen has no way in")?;
        let (steps, asked) = mpsc::channel();
        let (says, said) = mpsc::channel();
        let (tells, told) = mpsc::channel();
        thread::spawn(move || carry(to, from, &asked, &says));
        thread::spawn(move || {
            let last = Tail::new(REASON).drain_blocking(errors).unwrap_or_default();
            tells.send(one_line(&String::from_utf8_lossy(&last))).ok();
        });
        let mut hold = Self {
            child,
            to: Some(steps),
            from: said,
            why: told,
            waits,
        };
        match hold.from.recv_timeout(waits.start) {
            Ok(ready) if ready == "ready" => Ok(hold),
            Err(RecvTimeoutError::Timeout) => {
                hold.cut();
                Err(SILENT.to_owned())
            }
            _ => {
                let why = hold.why.recv_timeout(waits.parting);
                Err(why.unwrap_or_else(|_| SILENT.to_owned()))
            }
        }
    }

    /// Does the owner's steps, one line of JSON, and returns once they are done there. One that is not answered in time ends this.
    pub fn put(&mut self, steps: &str) -> Result<(), Missed> {
        let to = self.to.as_ref().ok_or(Missed::Lost)?;
        to.send(format!("{steps}\n")).map_err(|_| Missed::Lost)?;
        match self.from.recv_timeout(self.waits.step) {
            Ok(done) if done == "done" => Ok(()),
            Ok(why) => Err(Missed::Blocked(why)),
            Err(_) => {
                self.cut();
                Err(Missed::Lost)
            }
        }
    }

    /// Whether the window or the computer went away.
    pub fn lost(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    fn cut(&mut self) {
        self.to = None;
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        if self.to.take().is_some() {
            self.from.recv_timeout(self.waits.parting).ok();
        }
        self.cut();
    }
}

fn carry(
    mut to: ChildStdin,
    from: process::ChildStdout,
    asked: &Receiver<String>,
    says: &Sender<String>,
) {
    let mut from = BufReader::new(from);
    let mut answer = || {
        let mut said = String::new();
        let line = from.by_ref().take(ANSWER).read_line(&mut said);
        line.ok()?;
        said.strip_suffix('\n').map(str::to_owned)
    };
    let mut next = answer();
    while let Some(said) = next.take() {
        if says.send(said).is_err() {
            break;
        }
        let Ok(steps) = asked.recv() else { break };
        if to.write_all(steps.as_bytes()).is_ok() {
            next = answer();
        }
    }
    drop(to);
    io::copy(&mut from, &mut io::sink()).ok();
}
