use std::{
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use cooee_core::{Calls as _, clock, computer::Hold};

use super::{CLOSED, DELIVERY, Held, NO_WINDOW, Seen, With, lock_now};
use crate::hub::{Hub, HubError, away::OFF, live::Live, lock};

const BUSY: &str = "that bot is still busy";
pub(super) const STILL: &str = "The bot is still busy with its screen. Try again in a moment.";
pub(super) const MOVED_ON: &str = "The bot went on to something new. Have a look at it first.";
const OTHER: &str = "You have another bot’s screen. Press Done there first.";
const PAUSE: Duration = Duration::from_millis(20);

impl Hub {
    /// Gives the owner the screen of thread `id`'s bot, which stops and waits.
    pub fn take_screen(&self, id: &str) -> Result<(), HubError> {
        let alone = lock(&self.areas.screen.moves);
        if let Some(held) = self.areas.screen.holder() {
            let mine = held.id == id;
            return mine
                .then_some(())
                .ok_or_else(|| HubError::Refused(OTHER.to_owned()));
        }
        let live = self.live(id)?;
        {
            let mut l = lock(&live);
            l.seen()?;
            l.screen_with = With::Taking;
            self.overtaken(&mut l);
        }
        let taken = self.taken_over(id, &live);
        if taken.is_err() {
            let mut l = lock(&live);
            l.screen_with = With::Bot;
            if let Err(e) = l.publish(self, vec![]) {
                cooee_core::note!("cooee: {id}: {e}");
            }
            drop((l, alone));
            self.send_kept(id, &live);
        }
        taken
    }

    fn taken_over(&self, id: &str, live: &Mutex<Live>) -> Result<(), HubError> {
        let state = &self.areas.screen;
        let seen = self.delivered(live)?;
        let hold = Hold::take(state.ssh(), &self.areas.away.place, &seen.bot);
        let hold = hold.map_err(|why| {
            cooee_core::note!("cooee: {id}: its screen: {why}");
            let said = match why.as_str() {
                NO_WINDOW => CLOSED,
                BUSY => STILL,
                _ => OFF,
            };
            HubError::Refused(said.to_owned())
        })?;
        let working = {
            let l = lock(live);
            if l.seen()? != seen {
                return Err(HubError::Refused(MOVED_ON.to_owned()));
            }
            ["working", "blocked"].contains(&l.chat.turn.state.as_str())
        };
        if working {
            self.shed.cancel(&seen.terminal)?;
        }
        let mut l = lock(live);
        if l.meta.closed {
            return Err(HubError::Refused(CLOSED.to_owned()));
        }
        let mut holder = lock(&state.held);
        l.screen_with = With::Owner;
        l.publish(self, vec![])?;
        *holder = Some(Arc::new(Held {
            id: id.to_owned(),
            hold: Mutex::new(Some(hold)),
        }));
        Ok(())
    }

    fn delivered(&self, live: &Mutex<Live>) -> Result<Seen, HubError> {
        let longest = *self.areas.screen.delivery.get_or_init(|| DELIVERY);
        let start = clock::instant();
        loop {
            let l = lock(live);
            let unasked = lock_now(&l.reach.asking).is_some();
            if unasked && l.settled() || l.meta.closed {
                return l.seen();
            }
            drop(l);
            if start.elapsed() >= longest {
                return Err(HubError::Refused(STILL.to_owned()));
            }
            thread::sleep(PAUSE);
        }
    }
}
