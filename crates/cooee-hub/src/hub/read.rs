use cooee_core::{Body, Item};

use super::{Hub, HubError, live::Live, lock};

impl Hub {
    /// Marks the thread read up to item `item`.
    pub fn read(&self, id: &str, item: u64) -> Result<(), HubError> {
        let live = self.live(id)?;
        let mut live = lock(&live);
        if live.meta.read.is_some_and(|r| r >= item) {
            return Ok(());
        }
        live.meta.read = Some(item);
        Ok(self.save(&live)?)
    }

    /// Marks the thread unread from its newest item that isn't the owner's.
    pub fn unread(&self, id: &str) -> Result<(), HubError> {
        let live = self.live(id)?;
        let mut live = lock(&live);
        let theirs = |i: &&Item| !matches!(i.body, Body::You { .. });
        let Some(newest) = live.chat.items.iter().rev().find(theirs).map(|i| i.id) else {
            return Err(HubError::Refused("nothing here to read yet".to_owned()));
        };
        live.meta.read = Some(newest.saturating_sub(1));
        Ok(self.save(&live)?)
    }

    pub(super) fn unhide(&self, live: &mut Live) {
        if !live.meta.archived || live.meta.closed || !live.meta.past.is_empty() {
            return;
        }
        live.meta.archived = false;
        if let Err(e) = self.save(live) {
            cooee_core::note!("cooee: {e}");
        }
    }
}
