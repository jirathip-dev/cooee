use cooee_core::{Body, Item, Thread, api::RoomAsk, api::StreamEvent};

use crate::hub::{Hub, live::Live, lock, now};

#[derive(Debug, Default)]
pub(in crate::hub) struct OpenAsks {
    pub(in crate::hub) open: Vec<RoomAsk>,
    pub(in crate::hub) paused: u64,
}

pub(in crate::hub) fn waits_in_room(item: &Item) -> bool {
    matches!(&item.body, Body::Approval { tapped: None, chosen: None, card, .. } if card.line.is_none())
}

impl Live {
    pub(in crate::hub) fn ask_again(&mut self, ask: RoomAsk) {
        let has_turn = self
            .meta
            .round
            .first()
            .is_some_and(|t| t.member == ask.member);
        let seated = self.meta.members.iter().any(|m| m.session == ask.session);
        if !has_turn || !seated {
            return;
        }
        let since = ask.item.at.max(1);
        self.asks.paused = match self.asks.paused {
            0 => since,
            earlier => earlier.min(since),
        };
        self.asks.open.push(ask);
    }

    pub(super) fn go_on_once_answered(&mut self, at: u64) -> bool {
        if !self.asks.open.is_empty() || self.asks.paused == 0 {
            return false;
        }
        self.meta.asked_at += at.saturating_sub(self.asks.paused);
        self.asks.paused = 0;
        true
    }
}

impl Hub {
    pub(in crate::hub) fn room_ask(&self, meta: &Thread, item: Item) {
        let Ok(room) = self.live(&meta.room) else {
            return;
        };
        let mut l = lock(&room);
        let open = waits_in_room(&item);
        let (was, before) = (l.turn().state, l.asks.open.len());
        l.asks
            .open
            .retain(|a| a.session != meta.id || a.item.id != item.id);
        let ask = RoomAsk {
            member: meta.profile.clone(),
            session: meta.id.clone(),
            item,
        };
        l.emit(StreamEvent::RoomAsk(ask.clone()));
        let at = now();
        if open {
            l.asks.open.push(ask);
            if l.asks.paused == 0 {
                l.asks.paused = at;
            }
        } else if l.go_on_once_answered(at)
            && let Err(e) = self.save(&l)
        {
            cooee_core::note!("cooee: room {}: {e}", l.meta.id);
        }
        let turn = l.turn();
        if turn.state != was || l.asks.open.len() != before {
            l.emit(StreamEvent::State(turn));
            self.relist(&l);
        }
    }
}
