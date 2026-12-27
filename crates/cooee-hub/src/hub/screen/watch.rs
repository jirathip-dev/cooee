use std::{sync::Arc, time::Duration};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use cooee_core::computer::Picture;
use tokio::{sync::OwnedSemaphorePermit, time::timeout};

use super::Seen;
use crate::hub::{Hub, HubError, lock};

const LOOK: Duration = Duration::from_secs(1);
const LOOKS: u32 = 20;

/// A bot's screen as the owner watches it.
pub struct Frames {
    id: String,
    picture: Picture,
    _room: OwnedSemaphorePermit,
}

impl Hub {
    /// Starts showing thread `id`'s bot at work; call it inside a runtime.
    pub fn watch_screen(&self, id: &str) -> Result<Frames, HubError> {
        let bot = self.on_screen(id)?.bot;
        let state = &self.areas.screen;
        let room = Arc::clone(&state.room).try_acquire_owned();
        let room = room.map_err(|_| {
            HubError::Refused("Too many screens are open. Close one first.".to_owned())
        })?;
        let picture = Picture::open(state.ssh(), &self.areas.away.place, &bot);
        Ok(Frames {
            id: id.to_owned(),
            picture: picture.map_err(|e| HubError::Refused(e.to_string()))?,
            _room: room,
        })
    }

    /// The next picture of `frames`, a JPEG in base64; none: the screen closed, or no picture came for 20 s.
    pub async fn next_picture(&self, frames: &mut Frames) -> Option<String> {
        for _ in 0..LOOKS {
            self.on_screen(&frames.id).ok()?;
            if let Ok(picture) = timeout(LOOK, frames.picture.next()).await {
                self.on_screen(&frames.id).ok()?;
                return picture.map(|p| STANDARD.encode(p));
            }
        }
        None
    }

    fn on_screen(&self, id: &str) -> Result<Seen, HubError> {
        lock(&*self.live(id)?).seen()
    }
}
