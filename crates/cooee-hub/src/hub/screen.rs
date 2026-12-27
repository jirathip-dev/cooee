use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError},
    time::Duration,
};

use cooee_core::{
    Body, Change, Item, Screen,
    api::{STEPS, Step, encode},
    computer::{Hold, Missed},
};
use tokio::sync::Semaphore;

use super::{
    Hub, HubError,
    away::{SCREEN, machine},
    live::Live,
    lock, now,
};

mod take;
mod watch;

pub use watch::Frames;

const SSH: &str = "/usr/bin/ssh";
const HAND_OVER: &str = "browser_hand_over";
const NO_WINDOW: &str = "that bot has no window open";
const CLOSED: &str = "Its screen is closed now.";
const NOT_YOURS: &str = "Take control first.";
const WAITS: &str = "You have its screen. Press Done first.";
const DONE: &str = "I’m done with your screen. Have a look and carry on.";
const LOST: &str = "The bots’ computer closed the screen while you had it.";
const TAKING: &str = "You are taking its screen. Try again in a moment.";
const WATCHERS: usize = 4;
const DELIVERY: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum With {
    Bot,
    Taking,
    Owner,
}

struct Held {
    id: String,
    hold: Mutex<Option<Hold>>,
}

pub(super) struct State {
    ssh: OnceLock<PathBuf>,
    delivery: OnceLock<Duration>,
    moves: Mutex<()>,
    held: Mutex<Option<Arc<Held>>>,
    room: Arc<Semaphore>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            ssh: OnceLock::new(),
            delivery: OnceLock::new(),
            moves: Mutex::new(()),
            held: Mutex::new(None),
            room: Arc::new(Semaphore::new(WATCHERS)),
        }
    }
}

impl State {
    fn ssh(&self) -> &Path {
        self.ssh.get_or_init(|| PathBuf::from(SSH))
    }

    fn holder(&self) -> Option<Arc<Held>> {
        lock(&self.held).clone()
    }
}

fn lock_now<T>(mutex: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    match mutex.try_lock() {
        Ok(guard) => Some(guard),
        Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

const fn starts(i: &Item) -> bool {
    matches!(
        i.body,
        Body::You { aside: false, .. } | Body::Fresh { .. } | Body::Ended { .. }
    )
}

fn last_used(items: &[Item], from: u64) -> Option<(&str, &str)> {
    let newest = items.iter().rev();
    let mut turn = newest.take_while(|i| i.id > from && !starts(i));
    turn.find_map(|i| match &i.body {
        Body::Tool {
            subject, status, ..
        } => {
            let tool = subject.strip_prefix(SCREEN)?;
            let tool = tool.strip_prefix('/').or_else(|| tool.strip_prefix(": "))?;
            Some((tool, status.as_str()))
        }
        _ => None,
    })
}

#[derive(PartialEq, Eq)]
struct Seen {
    bot: String,
    terminal: String,
    turn: u64,
}

impl Live {
    fn seen(&self) -> Result<Seen, HubError> {
        if self.meta.closed || self.chat.turn.screen.is_none() {
            return Err(HubError::Refused(CLOSED.to_owned()));
        }
        let turn = self.chat.items.iter().rfind(|i| starts(i));
        Ok(Seen {
            bot: self.meta.profile.clone(),
            terminal: self.meta.terminal.clone(),
            turn: turn.map_or(0, |i| i.id).max(self.meta.turn_from),
        })
    }

    pub(super) fn screen_kept(&self) -> bool {
        self.screen_with != With::Bot
    }

    pub(super) fn screen(&self) -> Option<Screen> {
        if self.screen_with == With::Owner {
            return Some(Screen::Yours);
        }
        machine(&self.meta.terminal)?;
        let asks = last_used(&self.chat.items, self.meta.turn_from)? == (HAND_OVER, "completed");
        match self.chat.turn.state.as_str() {
            "ended" | "unconnected" => None,
            _ if self.off() => None,
            _ if asks => Some(Screen::Asks),
            "working" | "blocked" => Some(Screen::Live),
            _ => None,
        }
    }

    pub(super) fn screened(&mut self, mut changes: Vec<Change>) -> Vec<Change> {
        let text = matches!(changes.as_slice(), [Change::Text(_), ..]);
        if text || self.unloaded.is_some() {
            return changes;
        }
        let screen = self.screen();
        if self.chat.turn.screen == screen {
            return changes;
        }
        self.chat.turn.screen = screen;
        changes.retain(|c| !matches!(c, Change::State(_)));
        changes.push(Change::State(self.chat.turn.clone()));
        changes
    }

    pub(super) fn not_yours(&self) -> Result<(), HubError> {
        match self.screen_with {
            With::Bot => Ok(()),
            With::Taking => Err(HubError::Refused(TAKING.to_owned())),
            With::Owner => Err(HubError::Refused(WAITS.to_owned())),
        }
    }
}

impl Hub {
    /// Does the owner's `steps` on the screen they took in thread `id`, and returns once they are done there.
    pub fn use_screen(&self, id: &str, steps: &[Step]) -> Result<(), HubError> {
        if steps.len() > STEPS {
            return Err(HubError::Refused("that is too much at once".to_owned()));
        }
        let steps = encode(steps).map_err(|e| HubError::Refused(e.to_string()))?;
        let steps = String::from_utf8_lossy(&steps);
        let not_yours = || HubError::Refused(NOT_YOURS.to_owned());
        let held = self.areas.screen.holder().filter(|h| h.id == id);
        let held = held.ok_or_else(not_yours)?;
        let done = lock(&held.hold).as_mut().map(|h| h.put(&steps));
        match done.ok_or_else(not_yours)? {
            Ok(()) => Ok(()),
            Err(Missed::Blocked(why)) if why == NO_WINDOW => {
                Err(HubError::Refused(CLOSED.to_owned()))
            }
            Err(Missed::Blocked(why)) => Err(HubError::Refused(why)),
            Err(Missed::Lost) => {
                let _alone = lock(&self.areas.screen.moves);
                let now = self.areas.screen.holder();
                if now.is_some_and(|now| Arc::ptr_eq(&now, &held)) {
                    self.say_lost(id);
                }
                Err(HubError::Refused(LOST.to_owned()))
            }
        }
    }

    /// Gives thread `id`'s bot its screen back, and sends it what waited, or else tells it to carry on. When the screen closed before, the owner is told that instead.
    pub fn done_screen(&self, id: &str) -> Result<(), HubError> {
        let waited = {
            let _alone = lock(&self.areas.screen.moves);
            let held = self.areas.screen.holder().filter(|h| h.id == id);
            if held.is_some_and(|h| lock(&h.hold).as_mut().is_none_or(Hold::lost)) {
                self.say_lost(id);
                return Ok(());
            }
            self.give_back(id)?
        };
        match waited {
            None => {}
            Some(false) => {
                self.queue(id, DONE, &format!("screen-{:x}", now()), &[], None)?;
            }
            Some(true) => self.send_kept(id, &*self.live(id)?),
        }
        Ok(())
    }

    fn send_kept(&self, id: &str, live: &Mutex<Live>) {
        let next = Self::drain(&mut lock(live), now());
        if let Err(e) = self.send_queued(live, next) {
            cooee_core::note!("cooee: {id}: kept in the queue: {e}");
        }
    }

    pub(super) fn free_screen(&self, id: &str) -> Result<(), HubError> {
        let _alone = lock(&self.areas.screen.moves);
        self.give_back(id).map(drop)
    }

    fn give_back(&self, id: &str) -> Result<Option<bool>, HubError> {
        let held = lock(&self.areas.screen.held).take_if(|h| h.id == id);
        let Some(held) = held else {
            return Ok(None);
        };
        drop(lock(&held.hold).take());
        let live = self.live(id)?;
        let mut l = lock(&live);
        l.screen_with = With::Bot;
        let waited = l.has_waiting();
        l.publish(self, vec![])?;
        Ok(Some(waited))
    }

    pub(super) fn lost_screen(&self) {
        let state = &self.areas.screen;
        let Some(_alone) = lock_now(&state.moves) else {
            return;
        };
        let gone = |held: &Arc<Held>| {
            lock_now(&held.hold).is_some_and(|mut h| h.as_mut().is_none_or(Hold::lost))
        };
        if let Some(held) = state.holder().filter(gone) {
            self.say_lost(&held.id);
        }
    }

    fn say_lost(&self, id: &str) {
        let told = self.give_back(id).and_then(|_| {
            let live = self.live(id)?;
            let mut l = lock(&live);
            Ok(l.note(self, LOST.to_owned())?)
        });
        if let Err(e) = told {
            cooee_core::note!("cooee: {id}: {e}");
        }
    }
}

#[cfg(test)]
mod tests;
