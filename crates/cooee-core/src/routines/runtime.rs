//! What runs the routines (#3): the [`Runner`] ticks schedules, the consolidation and the heartbeat, takes GitHub
//! deliveries, signed POSTs and mail, runs scripts and keeps the daily cap and the stall guard, on a [`Host`] that
//! owns the threads (the server's hub); the HTTP listener for `[hooks]` is the server's.

mod beat;
mod book;
mod builtin;
mod catch_up;
mod end;
mod guard;
mod hooks;
mod script;
#[cfg(test)]
mod tests;
mod tick;
mod webhook;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, UNIX_EPOCH},
};

pub use guard::{Guarded, Guards};

use super::{Hooks, Mark, Routines, Who};
use crate::{Body, Thread, mail::Inbox};

/// Runs `step` on `runner` now and then every `pause` after it returns, until the runner is dropped.
fn repeat<H: Host>(
    runner: &Arc<Runner<H>>,
    pause: Duration,
    step: impl Fn(&Arc<Runner<H>>) + Send + 'static,
) {
    let runner = Arc::downgrade(runner);
    std::thread::spawn(move || {
        while let Some(r) = runner.upgrade() {
            step(&r);
            drop(r);
            crate::clock::sleep(pause);
        }
    });
}

/// What approving a proposal card does: its line in the chat, or why it failed.
pub type Approved = Box<dyn FnOnce() -> Result<String, String> + Send>;

/// What picking an option of a keep-running card does (`keep` or `stop`).
pub type Picked = Box<dyn FnOnce(&str) -> Result<String, String> + Send>;

/// A passive push that opens `url`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    /// Its title.
    pub title: String,
    /// Its body.
    pub body: String,
    /// What a newer one replaces.
    pub tag: String,
    /// What it opens.
    pub url: String,
    /// The item it is about (0: none).
    pub item: u64,
}

/// A background run that starts a new thread: its first message, its key (the thread's `random_id`), the routine it
/// shows and shed's approval policy, if not the agent's.
#[derive(Debug, Clone, Copy)]
pub struct Launch<'a> {
    /// The first message.
    pub text: &'a str,
    /// Its key: a run again with it adopts the first.
    pub key: &'a str,
    /// The routine it came from.
    pub routine: &'a Mark,
    /// The approval policy it runs under, if not the agent's.
    pub policy: Option<&'a str>,
}

/// What the routines need of the threads: the server's hub.
pub trait Host: Send + Sync + 'static {
    /// Thread `thread`, when `token` is its agent's MCP token.
    fn token_of(&self, thread: &str, token: &str) -> Result<Thread, String>;
    /// Persona `persona`'s inbox, if it has one.
    fn inbox(&self, persona: &str) -> Option<Inbox>;
    /// Adds `body` to thread `thread`.
    fn say(&self, thread: &str, body: Body) -> Result<(), String>;
    /// A card in `thread` saying what (tool) and its detail; approving it with Face ID runs `then`.
    fn propose_later(
        &self,
        thread: &str,
        what: (String, String),
        then: Approved,
    ) -> Result<(), String>;
    /// A keep-running card in `thread` asking `what`, with `keep` and `stop`.
    fn ask_keep(&self, thread: &str, what: String, then: Picked) -> Result<(), String>;
    /// Thread `id`.
    fn thread(&self, id: &str) -> Result<Thread, String>;
    /// Whether thread `id` has items the owner hasn't seen.
    fn unseen(&self, id: &str) -> bool;
    /// What persona `persona`'s threads said after line `mark` (with `owner_only`, only when the owner spoke), and the newest line's time: see [`crate::history::since`].
    fn news(&self, persona: &str, since: (u64, bool)) -> Result<Option<(String, u64)>, String>;
    /// Queues `text` keyed `key` in thread `thread` as routine `routine`'s message.
    fn queue_as(&self, thread: &str, text: (&str, &str), routine: &Mark) -> Result<(), String>;
    /// Starts a new thread as `who` with `launch`'s first message: its id.
    fn start(&self, who: &Who, launch: Launch<'_>) -> Result<String, String>;
    /// The model and effort a background run of `agent` picks when it names none (#219): its provider's cheapest.
    fn cheapest(&self, agent: &str) -> (String, String);
    /// Sends a passive push to the owner's devices.
    fn alert(&self, alert: &Alert);
    /// `GET url` with `headers`: the status and the body.
    fn get(&self, url: &str, headers: &[String]) -> Result<(u16, String), String>;
}

/// The routines and what runs them.
pub struct Runner<H: Host> {
    pub(super) hub: Arc<H>,
    pub(super) data: PathBuf,
    pub(super) config: Option<PathBuf>,
    pub(super) hooks: Option<Hooks>,
    pub(super) file: Routines,
    pub(super) lock: Mutex<()>,
    pub(super) offset: Mutex<(i32, u64)>,
    pub(super) pinned: Option<i32>,
}

const HOUR: u64 = 3_600_000;

/// Unix milliseconds now.
#[must_use]
pub fn now() -> u64 {
    crate::clock::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

impl<H: Host> Runner<H> {
    /// The routines of config folder `config` (none: the data folder), their run state in `data`, run on `hub`; GitHub events come on `hooks`.
    #[must_use]
    pub fn new(hub: Arc<H>, (config, data): (Option<&Path>, &Path), hooks: Option<Hooks>) -> Self {
        Self {
            hub,
            data: data.to_owned(),
            config: config.map(ToOwned::to_owned),
            hooks,
            file: Routines::new(config.unwrap_or(data), data),
            lock: Mutex::new(()),
            offset: Mutex::new((0, 0)),
            pinned: None,
        }
    }

    /// The same runner on UTC offset `minutes` always, never this Mac's (a host's tests, or a fixed zone).
    #[must_use]
    pub fn pinned(self, minutes: i32) -> Self {
        Self {
            pinned: Some(minutes),
            ..self
        }
    }

    /// Runs [`Runner::tick`] every `beat`, from now on; with `[hooks]`, [`Runner::catch_up`] every 15 minutes (the server serves the hooks' listener).
    /// Each stops once the runner is dropped: it holds the runner (and so its host) only while it runs a step, so a
    /// server stopped in-process frees its hub and files.
    pub fn every(runner: &Arc<Self>, beat: Duration) {
        if runner.hooks.is_some() {
            repeat(runner, Duration::from_mins(15), |r| r.catch_up(now()));
        }
        repeat(runner, beat, |r| r.tick(now()));
    }

    /// This Mac's UTC offset in minutes at `now` (unless [`Runner::pinned`]), read from `date +%z` at most once an hour.
    pub fn offset(&self, now: u64) -> i32 {
        if let Some(m) = self.pinned {
            return m;
        }
        let mut o = self.offset.lock().unwrap_or_else(PoisonError::into_inner);
        if o.1 == 0 || now.saturating_sub(o.1) >= HOUR {
            let out = crate::runner::command("date").arg("+%z").output();
            let text = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
            match text.ok().as_deref().and_then(minutes) {
                Some(m) => *o = (m, now),
                None => {
                    crate::note!("cooee: routines: can't read the UTC offset; using {}", o.0);
                }
            }
        }
        o.0
    }
}

fn minutes(z: &str) -> Option<i32> {
    let (sign, hhmm) = z.split_at_checked(1)?;
    let n: i32 = hhmm.parse().ok().filter(|_| hhmm.len() == 4)?;
    let m = n / 100 * 60 + n % 100;
    match sign {
        "+" => Some(m),
        "-" => Some(-m),
        _ => None,
    }
}

fn alert(title: String, body: String, tag: &str, url: String) -> Alert {
    Alert {
        title,
        body,
        tag: tag.to_owned(),
        url,
        item: 0,
    }
}
