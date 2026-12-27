use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
};

use cooee_core::{
    Calls as _, Kind, Thread, Turn,
    api::{Pending, Slice},
    storage::{Retained, Storage},
};
use tokio::sync::broadcast;

use super::{
    Hub, HubError, LAG, Out, Resume,
    away::unlinked,
    live::{Live, REV},
    lock, now, waits,
};

impl Hub {
    /// Renames the thread.
    pub fn retitle(&self, id: &str, title: &str) -> Result<(), HubError> {
        let title: String = title.trim().chars().take(80).collect();
        if title.is_empty() {
            return Err(HubError::Refused("a title can't be empty".to_owned()));
        }
        let live = self.live(id)?;
        let mut live = lock(&live);
        if live.meta.persona_chat() {
            return Err(HubError::Refused(
                "ONE_CHAT: a persona's one chat keeps its name".to_owned(),
            ));
        }
        live.meta.title = title;
        Ok(self.save(&live)?)
    }

    /// Archives the thread (`on`) or restores it.
    pub fn archive(&self, id: &str, on: bool) -> Result<(), HubError> {
        let live = self.live(id)?;
        let mut live = lock(&live);
        if !on && !live.meta.past.is_empty() {
            return Err(HubError::Refused(
                "PAST_SESSION: a past session stays read-only".to_owned(),
            ));
        }
        live.meta.archived = on;
        Ok(self.save(&live)?)
    }

    pub fn mute(&self, id: &str, until: u64) -> Result<(), HubError> {
        let live = self.live(id)?;
        let mut live = lock(&live);
        live.meta.muted = until;
        Ok(self.save(&live)?)
    }

    /// File `name` sent in thread `id`: its path, if it is one of that thread's.
    pub fn file(&self, id: &str, name: &str) -> Result<PathBuf, HubError> {
        self.live(id)?;
        let plain = !name.starts_with('.')
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
        let path = self.files.join(id).join(name);
        if plain && path.is_file() {
            Ok(path)
        } else {
            Err(HubError::NoThread(format!("{id}/{name}")))
        }
    }

    /// What the data folder holds (#1337).
    pub fn storage(&self) -> Result<Storage, HubError> {
        Ok(self.store.storage()?)
    }

    /// Runs the hourly retention pass now with `config`'s `[history]` (#1337).
    pub fn prune(&self, config: &cooee_core::Config) -> Result<Retained, HubError> {
        Ok(self.store.retain(now(), &config.history)?)
    }

    /// Cancels the turn in progress; in a room, stop: the member taking its turn is cancelled and the rest dropped.
    pub fn cancel(&self, id: &str) -> Result<(), HubError> {
        let live = self.live(id)?;
        let (kind, terminal) = {
            let l = lock(&live);
            (l.meta.kind.clone(), l.meta.terminal.clone())
        };
        if kind == Kind::Room {
            return self.stop_round(id, "stop", "");
        }
        let Err(e) = self.shed.cancel(&terminal) else {
            return Ok(());
        };
        if self.stopped(&live, &terminal, &e)? {
            return Ok(());
        }
        Err(e.into())
    }

    /// Closes the thread: kills and removes its terminal, once.
    pub fn close(&self, id: &str) -> Result<(), HubError> {
        let live = self.live(id)?;
        let terminal = {
            let l = lock(&live);
            if l.meta.closed {
                return Ok(());
            }
            l.meta.terminal.clone()
        };
        match self.shed.close(&terminal) {
            Err(e) if unlinked(&e).is_some() => self.discard(&terminal),
            done => done?,
        }
        lock(&live).meta.closed = true;
        self.free_screen(id)?;
        let mut live = lock(&live);
        self.unask(&live.meta);
        self.save(&live)?;
        if live.chat.turn.state != "ended" {
            let changes = live
                .chat
                .ended(now(), 0, "The thread was closed.".to_owned());
            live.publish(self, changes)?;
        }
        let now_at = live.meta.terminal.clone();
        drop(live);
        if now_at != terminal {
            self.discard(&now_at);
        }
        Ok(())
    }

    /// The thread's meta.
    pub fn thread(&self, id: &str) -> Result<(Thread, Turn), HubError> {
        let live = self.entry(id)?;
        let live = lock(&live);
        Ok((live.meta.clone(), live.chat.turn.clone()))
    }

    /// Up to `before` items before item `around` and `after` after it (with it); without `around`, the newest `before` items.
    pub fn slice(
        &self,
        id: &str,
        around: Option<u64>,
        before: usize,
        after: usize,
    ) -> Result<Slice, HubError> {
        let entry = self.entry(id)?;
        let mut live = lock(&entry);
        let cold = around.is_none() && live.unloaded.is_some();
        let tail = cold.then(|| self.store.tail(id, before)).flatten();
        let (page, skipped_before, skipped_after, waiting) =
            if let Some((page, older, cards)) = tail {
                if let Some(hub) = self.areas.route.me.get().and_then(std::sync::Weak::upgrade) {
                    let warm = entry.clone();
                    std::thread::spawn(move || hub.warm(&warm).ok());
                }
                (page, older, 0, cards.into_iter().find(|i| waits(&i.body)))
            } else {
                self.load(&mut live)?;
                let items = &live.chat.items;
                let (from, to) = match around.map(|a| items.partition_point(|i| i.id < a)) {
                    Some(at) => (at.saturating_sub(before), (at + after + 1).min(items.len())),
                    None => (items.len().saturating_sub(before), items.len()),
                };
                let page = items.get(from..to.max(from)).unwrap_or_default().to_vec();
                let waiting = items.iter().find(|i| waits(&i.body)).cloned();
                (page, from, items.len() - to.max(from), waiting)
            };
        Ok(Slice {
            items: page,
            skipped_before,
            skipped_after,
            turn: live.turn(),
            taking: live.taking(),
            cursor: format!("{}.{}", self.boot, REV.load(Ordering::Relaxed)),
            pending: live.pending().map(|q| Pending {
                text: q.text.clone(),
                random_id: live.meta.random_id.clone(),
            }),
            queue: live.meta.queue.clone(),
            waiting,
            asks: live.asks.open.clone(),
        })
    }

    /// Subscribes to thread `id`'s page events after `cursor` (`<boot>.<rev>`), in one step under the thread's lock, so nothing is missed or doubled.
    pub fn subscribe(
        &self,
        id: &str,
        cursor: &str,
    ) -> Result<(Resume, broadcast::Receiver<Out>), HubError> {
        self.subscribe_mac(id, cursor).map(|(r, rx, _)| (r, rx))
    }

    /// [`Hub::subscribe`] for a Mac's window, open whether or not anyone is there: while the last value is held, the stream alone doesn't count as the owner reading the chat.
    pub fn subscribe_mac(
        &self,
        id: &str,
        cursor: &str,
    ) -> Result<(Resume, broadcast::Receiver<Out>, Arc<()>), HubError> {
        let live = self.entry(id)?;
        let mut live = lock(&live);
        let resume = self.since(&live, cursor);
        let mac = Arc::clone(&live.macs);
        let tx = live.tx.get_or_insert_with(|| broadcast::channel(LAG).0);
        Ok((resume, tx.subscribe(), mac))
    }

    #[must_use]
    pub fn unchanged_since(&self, id: &str, cursor: &str) -> bool {
        self.entry(id).is_ok_and(|live| {
            matches!(self.since(&lock(&live), cursor), Resume::Replay(outs) if outs.is_empty())
        })
    }

    fn since(&self, live: &Live, cursor: &str) -> Resume {
        let rev = cursor
            .strip_prefix(&self.boot)
            .and_then(|s| s.strip_prefix('.'))
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|s| *s <= REV.load(Ordering::Relaxed));
        let first = live.trimmed + 1;
        match rev {
            Some(s) if s + 1 >= first => Resume::Replay(
                live.ring
                    .iter()
                    .filter(|(_, o)| o.rev > s)
                    .map(|(_, o)| o.clone())
                    .collect(),
            ),
            _ => Resume::Reset,
        }
    }

    #[must_use]
    pub fn event_id(&self, out: &Out) -> String {
        format!("{}.{}", self.boot, out.rev)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, mpsc};
    use std::time::Duration;
    use std::{fs, thread};

    use cooee_core::Body;
    use serde_json::json;

    use super::super::tests::{hub, scratch, seed};
    use super::super::*;

    #[test]
    #[ignore = "nightly perf gate (local/perf)"]
    fn r6_requests_over_a_long_log_are_within_budget() {
        let dir = scratch("budget");
        let mut lines = String::new();
        for v in 0..30 {
            for id in 1..=1000 {
                let line = json!({ "id": id, "at": id, "seq": v * 1000 + id, "kind": "agent", "text": format!("reply {id} v{v}"), "stop_reason": "end_turn" });
                lines += &line.to_string();
                lines.push('\n');
            }
        }
        seed(&dir, "long", &lines);
        let hub = hub(&dir);
        let at = cooee_core::clock::instant();
        let slice = hub.slice("long", Some(500), 50, 50).unwrap();
        let newest = hub.slice("long", None, 500, 0).unwrap();
        let rows = hub.list();
        hub.thread("long").unwrap();
        let took = at.elapsed();
        assert_eq!((slice.items.len(), slice.skipped_before), (101, 449));
        assert_eq!(
            slice.items[0].body,
            Body::Agent {
                text: "reply 450 v29".into(),
                stop_reason: "end_turn".into()
            }
        );
        assert_eq!((newest.items.len(), rows.len()), (500, 1));
        if option_env!("GATEKEEPER_HOST") == Some("ci") {
            assert!(took < Duration::from_millis(300), "{took:?}");
        } else {
            cooee_core::note!("slices of a 30-version thread: {took:?}");
        }
    }

    #[test]
    fn a_thread_opened_right_after_start_has_its_items_and_its_row_matches() {
        let dir = scratch("lazy");
        let option = |id: &str| json!({ "id": id, "name": id, "kind": "allow_once" });
        let lines = [
            json!({ "id": 1, "at": 1, "seq": 1, "kind": "you", "text": "go", "random_id": "r1" }),
            json!({ "id": 2, "at": 2, "seq": 2, "kind": "agent", "text": "ok", "stop_reason": "end_turn" }),
            json!({ "id": 3, "at": 3, "seq": 3, "kind": "you", "text": "more", "random_id": "r2" }),
            json!({ "id": 4, "at": 4, "seq": 4, "kind": "approval", "tool": "Edit a.rs", "options": [option("allow")] }),
            json!({ "id": 5, "at": 5, "seq": 5, "kind": "tool", "call": "c", "title": "ls", "status": "completed" }),
            json!({ "id": 6, "at": 6, "seq": 6, "kind": "agent", "text": "first\nlast line", "stop_reason": "end_turn" }),
        ];
        let jsonl = lines.map(|l| l.to_string() + "\n").concat();
        seed(&dir, "a", &jsonl);
        let meta = json!({ "format": 1, "thread": { "id": "a", "title": "a", "messages": [], "terminal": "cooee-a", "read": 2 } });
        fs::write(dir.join("data/threads/a.json"), meta.to_string()).unwrap();
        let hub = hub(&dir);
        let unloaded = |hub: &Hub| lock(&lock(&hub.threads)["a"]).unloaded.is_some();
        assert!(unloaded(&hub));
        let row = json!(hub.list());
        assert_eq!(row[0]["unseen"], 3, "{row}");
        let slice = hub.slice("a", None, 100, 0).unwrap();
        let ids: Vec<u64> = slice.items.iter().map(|i| i.id).collect();
        assert_eq!(ids, [1, 2, 3, 4, 5, 6]);
        assert_eq!(json!(hub.list()), row);
    }

    #[test]
    #[ignore = "nightly perf gate (local/perf)"]
    fn the_list_over_200_threads_of_500_items_takes_no_threads_lock() {
        let dir = scratch("list-unlocked");
        let item = |id: u64| {
            json!({ "id": id, "at": id, "seq": id, "kind": "agent", "text": "hi", "stop_reason": "end_turn" })
                .to_string()
                + "\n"
        };
        let items: String = (1..=500).map(item).collect();
        for t in 0..200 {
            seed(&dir, &format!("t{t}"), &items);
        }
        let hub = hub(&dir);
        hub.slice("t0", None, 10, 0).unwrap();
        let held: Vec<_> = hub.all();
        let guards: Vec<_> = held.iter().map(|l| lock(l)).collect();
        let (tx, rx) = mpsc::channel();
        let lister = Arc::clone(&hub);
        thread::spawn(move || tx.send(lister.list()).unwrap());
        let rows = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("list waited on a thread's lock");
        drop(guards);
        assert_eq!(rows.len(), 200);
        assert!(rows.iter().all(|r| r.at == Some(500) && r.unseen == 500));
    }
}
