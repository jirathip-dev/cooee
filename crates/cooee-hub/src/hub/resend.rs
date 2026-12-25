use cooee_core::{Body, Change, Item, Kind, Queued, agents::show};

use super::{Hub, HubError, Recipe, fallback, lock, now};

fn last_said(items: &[Item]) -> Option<Queued> {
    let said = items.iter().filter_map(|i| match &i.body {
        Body::You {
            text,
            files,
            routine,
            via,
            ..
        } => {
            let q = Queued {
                text: text.clone(),
                files: files.clone(),
                routine: routine.clone(),
                via: *via,
                ..Queued::default()
            };
            Some((i.at, i.id, q))
        }
        Body::Card(r) => {
            let sent = r.sent.as_ref()?;
            let q = Queued {
                text: show::said(&sent.answer),
                ..Queued::default()
            };
            Some((sent.at, i.id, q))
        }
        _ => None,
    });
    let (_, item, q) = said.max_by_key(|(at, id, _)| (*at, *id))?;
    Some(Queued {
        random_id: format!("resend-{item}-{}", now()),
        acted: Some(item),
        ..q
    })
}

impl Hub {
    /// Sends thread `id`'s last message again after its turn failed, its agent started again as `recipe` says when it stopped. The chat keeps its one bubble; nothing failed: nothing.
    pub fn resend(&self, id: &str, recipe: &Recipe) -> Result<(), HubError> {
        let live = self.live(id)?;
        let q = {
            let mut l = lock(&live);
            let failed = matches!(
                l.chat.turn.state.as_str(),
                "error" | "limited" | "ended" | "unconnected"
            );
            let own = l.meta.kind != Kind::Room && l.meta.room.is_empty();
            if !failed || !own || l.meta.closed || l.pending.is_some() {
                return Ok(());
            }
            let Some(q) = last_said(&l.chat.items) else {
                return Ok(());
            };
            let waited = fallback::leave(&mut l.chat, now()).map(Change::Item);
            l.chat.turn.report("working", None);
            let turn = Change::State(l.chat.turn.clone());
            l.publish(self, waited.into_iter().chain([turn]).collect())?;
            q
        };
        let started = self.start_again(id, recipe, &live, true);
        let sent = started.and_then(|_| self.deliver(&live, q, ""));
        sent.map(drop).inspect_err(|e| {
            let mut l = lock(&live);
            l.chat.turn.report("error", Some(e.to_string()));
            let turn = Change::State(l.chat.turn.clone());
            if let Err(e) = l.publish(self, vec![turn]) {
                cooee_core::note!("cooee: {e}");
            }
        })
    }
}
