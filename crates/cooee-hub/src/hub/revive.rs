use std::{
    sync::{Mutex, Weak},
    thread,
};

use cooee_core::{Item, Queued, shed_proto::ErrorCode};

use super::{
    Hub, HubError, away::machine, live::Live, lock, now, restart::not_started, start::opening,
};
use crate::recipe::{again, refused};

impl Live {
    pub(super) fn gone_there(&self, e: &HubError) -> bool {
        let gone = matches!(e, HubError::Shed(e) if e.code() == Some(ErrorCode::NoSuchTerminal));
        let own = self.meta.room.is_empty() && !self.meta.closed;
        gone && own && machine(&self.meta.terminal).is_some()
    }
}

impl Hub {
    pub(super) fn keep_for_restart(&self, live: &Mutex<Live>, q: Queued) -> Result<(), HubError> {
        let mut l = lock(live);
        if !l.meta.queue.iter().any(|k| k.random_id == q.random_id) {
            l.meta.queue.push(q);
            self.queued(&mut l)?;
        }
        let me = self.areas.route.me.get().and_then(Weak::upgrade);
        if let Some(me) = me.filter(|_| !l.reach.restarting) {
            l.reach.restarting = true;
            let id = l.meta.id.clone();
            thread::spawn(move || {
                if let Err(e) = me.revive(&id) {
                    cooee_core::note!("cooee: {id}: kept in the queue: {e}");
                }
            });
        }
        Ok(())
    }

    fn revive(&self, id: &str) -> Result<(), HubError> {
        let live = self.live(id)?;
        let started = self.start_lost(id, &live);
        let next = {
            let mut l = lock(&live);
            l.reach.restarting = false;
            if let Err(e) = started {
                let why = not_started(&e);
                l.wait_longer(now());
                if !l.just_said(&why) {
                    l.note(self, why)?;
                }
                return Err(e);
            }
            l.again.values_mut().for_each(super::queue::Again::due);
            Self::drain(&mut l, now())
        };
        let Some(q) = next else { return Ok(()) };
        let what = opening(&q.text);
        let sent = self.deliver(&live, q, "").map(drop);
        self.said_refused(&live, &what, sent)
    }

    fn start_lost(&self, id: &str, live: &Mutex<Live>) -> Result<(), HubError> {
        let logins = self.logins().ok_or_else(|| refused("no sign-ins yet"))?;
        let dirs = (self.data.as_path(), self.config_dir());
        let (recipe, _) = again(self, logins, dirs, id)?;
        self.start_again(id, &recipe, live, true).map(drop)
    }

    pub(super) fn send_on(
        &self,
        id: &str,
        (text, random_id): (&str, &str),
        before: &str,
    ) -> Result<Item, HubError> {
        let sent = self.send_after(id, text, random_id, &[], before, None);
        let live = self.live(id)?;
        if !matches!(&sent, Err(e) if lock(&live).gone_there(e)) {
            return sent;
        }
        self.start_lost(id, &live)?;
        let brief = lock(&live).meta.handover.clone();
        let before = format!("{brief}\n\n{before}");
        self.send_after(id, text, random_id, &[], before.trim(), None)
    }
}
