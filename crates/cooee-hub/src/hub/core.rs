use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, mpsc},
    time::{Duration, UNIX_EPOCH},
};

use cooee_core::{
    Body, Config, Item, Shed, ShedError, Store, StoreError,
    api::StreamEvent,
    logins::LoginError,
    shed_proto::{TerminalInfo, flow},
};

use super::live::Live;
use super::stored::stored;
use super::{areas::Areas, home};
use crate::push::Push;

pub(super) const LAG: usize = 256;

pub(super) const LABEL: &str = "cooee";

pub(super) const STUCK: u64 = 30 * 60 * 1000;

pub(super) const TICK: Duration = Duration::from_secs(30);
pub(super) const SURFACE_EVERY: Duration = Duration::from_secs(5);

/// Why a thread action failed.
#[derive(Debug, thiserror::Error)]
pub enum HubError {
    #[error("no thread {0}")]
    NoThread(String),
    #[error("{0}")]
    Refused(String),
    #[error("{0}")]
    Stale(String),
    #[error("{}", super::away::plain(.0))]
    Shed(#[from] ShedError),
    #[error("The message may not have reached the agent: {0}")]
    Unsure(ShedError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<LoginError> for HubError {
    fn from(e: LoginError) -> Self {
        match e {
            LoginError::Refused(why) => Self::Refused(why),
            LoginError::Shed(e) => Self::Shed(e),
        }
    }
}

/// One page event: its number in the thread and the typed event (its SSE name is [`StreamEvent::name`], its data line [`StreamEvent::data`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Out {
    /// The hub-wide rev: counts up from 1 across every thread since this server started.
    pub rev: u64,
    /// The event.
    pub event: StreamEvent,
}

/// What the hub opens from: an area takes what it needs.
pub struct Seed<'a> {
    /// The shed the threads run on.
    pub shed: Shed,
    /// The providers that read each agent's tool calls.
    pub providers: cooee_core::Providers,
    /// The data folder.
    pub data: &'a Path,
    /// The config: roots, its path, APNs and the approval expiry.
    pub config: &'a Config,
}

/// The threads and the shed they run on.
pub struct Hub {
    pub shed: Shed,
    pub(super) providers: cooee_core::Providers,
    pub(super) store: Store,
    pub(super) scratch: PathBuf,
    pub(super) files: PathBuf,
    pub(super) push: Push,
    pub(super) config: Option<PathBuf>,
    pub(super) boot: String,
    pub(super) threads: Mutex<BTreeMap<String, Arc<Mutex<Live>>>>,
    pub(super) terminals: Mutex<HashMap<String, Arc<Mutex<Live>>>>,
    pub(super) discarded: Mutex<BTreeSet<String>>,
    pub(super) last: Mutex<u64>,
    pub(super) data: PathBuf,
    pub(super) url: OnceLock<String>,
    pub(super) turns: mpsc::Sender<String>,
    pub(super) texts: mpsc::Sender<String>,
    pub(super) home: home::Home,
    pub(super) areas: Areas,
}

#[must_use]
pub fn now() -> u64 {
    cooee_core::clock::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn outside(folder: &Path) -> HubError {
    HubError::Refused(format!(
        "{} is not inside a configured root",
        folder.display()
    ))
}

pub(super) fn refused(path: &Path, e: &io::Error) -> HubError {
    HubError::Refused(format!("{}: {e}", path.display()))
}

impl Hub {
    /// Loads the stored threads, re-attaches the open ones to shed and starts the hub's workers.
    pub fn open(seed: Seed<'_>) -> Result<Arc<Self>, HubError> {
        let store = Store::open(seed.data)?;
        let areas = Areas::open(&seed)?;
        let Seed {
            shed,
            providers,
            data,
            config,
            ..
        } = seed;
        let (threads, terminals) = stored(&store, &providers)?;
        let (turns, next) = mpsc::channel();
        let (texts, unsent) = mpsc::channel();
        let hub = Arc::new(Self {
            home: home::Home::new(&threads),
            shed,
            providers,
            store,
            scratch: data.join("scratch"),
            files: data.join("files"),
            push: Push::new(data).with_apns(config.apns.clone()),
            config: config.path.clone(),
            boot: format!("{:x}", now()),
            threads: Mutex::new(threads),
            terminals: Mutex::new(terminals),
            discarded: Mutex::new(super::discard::kept(data)),
            last: Mutex::new(0),
            data: data.to_owned(),
            url: OnceLock::new(),
            turns,
            texts,
            areas,
        });
        hub.one_chat_each();
        hub.start_workers(next, unsent);
        hub.keep_me();
        Ok(hub)
    }

    pub(super) fn live(&self, id: &str) -> Result<Arc<Mutex<Live>>, HubError> {
        let live = self.entry(id)?;
        self.load(&mut lock(&live))?;
        Ok(live)
    }

    pub(super) fn entry(&self, id: &str) -> Result<Arc<Mutex<Live>>, HubError> {
        lock(&self.threads)
            .get(id)
            .cloned()
            .ok_or_else(|| HubError::NoThread(id.to_owned()))
    }

    pub(super) fn load(&self, live: &mut Live) -> Result<(), StoreError> {
        live.used = now();
        if live.unloaded.is_some() {
            live.fill(self.store.items(&live.meta.id)?);
        }
        Ok(())
    }

    pub(super) fn warm(&self, live: &Mutex<Live>) -> Result<(), StoreError> {
        let id = Some(lock(live)).and_then(|l| l.unloaded.is_some().then(|| l.meta.id.clone()));
        let items = id.map(|id| self.store.items(&id)).transpose()?;
        let mut live = lock(live);
        if let Some(items) = items.filter(|_| live.unloaded.is_some()) {
            live.fill(items);
        }
        Ok(())
    }

    pub(super) fn unload(&self, now: u64) {
        for live in self.all() {
            let mut live = lock(&live);
            live.trim(now);
            live.unload(now);
        }
    }

    pub(super) fn flush_text(&self, id: String) {
        let Some(live) = lock(&self.threads).get(&id).cloned() else {
            return;
        };
        let due = lock(&live).tick(now());
        if let Some(due) = due {
            cooee_core::clock::sleep(Duration::from_millis(due.saturating_sub(now())));
            self.texts.send(id).ok();
        }
    }

    pub(super) fn all(&self) -> Vec<Arc<Mutex<Live>>> {
        lock(&self.threads).values().cloned().collect()
    }

    pub(super) fn insert(&self, id: String, terminal: String, live: &Arc<Mutex<Live>>) {
        lock(&self.terminals).insert(terminal, Arc::clone(live));
        lock(&self.threads).insert(id, Arc::clone(live));
        self.relist(&lock(live));
    }

    pub(super) fn remove(&self, id: &str) {
        if let Some(live) = lock(&self.threads).remove(id) {
            lock(&self.terminals).retain(|_, l| !Arc::ptr_eq(l, &live));
        }
        self.home.forget(id);
        self.untell(id);
    }

    /// The push subscriptions and key.
    #[must_use]
    pub fn push(&self) -> &Push {
        &self.push
    }
}

pub(super) fn terminal_alive(t: &TerminalInfo) -> bool {
    matches!(
        t.flow.state,
        flow::Life::Starting | flow::Life::Running | flow::Life::Asleep | flow::Life::Done
    )
}

impl From<HubError> for io::Error {
    fn from(e: HubError) -> Self {
        io::Error::other(e.to_string())
    }
}

pub(super) fn first_waiting(items: &[Item]) -> Option<&Item> {
    let config = |i: &&Item| matches!(&i.body, Body::Approval { chosen: None, card, .. } if card.form.as_deref() == Some("config") && card.line.is_none());
    let unread = |i: &&Item| matches!(&i.body, Body::Unknown(u) if u.waits());
    let config = items.iter().find(config);
    config.or_else(|| items.iter().find(unread))
}

#[cfg(test)]
mod tests {
    use cooee_core::shed_proto::{EventKind, Reported};
    use serde_json::json;

    use super::super::live::{IDLE, REPLAY};
    use super::super::tests::{event, hub, scratch, seed};
    use super::super::*;

    #[test]
    fn an_idle_threads_chat_unloads_and_reloads_intact() {
        let dir = scratch("unload");
        let item = |id: u64, text: &str| {
            json!({ "id": id, "at": id, "seq": id, "kind": "agent", "text": text, "stop_reason": "end_turn" })
                .to_string()
                + "\n"
        };
        seed(&dir, "a", &(item(1, "one") + &item(2, "two")));
        let hub = hub(&dir);
        let unloaded = |hub: &Hub| lock(&lock(&hub.threads)["a"]).unloaded.is_some();
        let before = hub.slice("a", Some(2), 10, 0).unwrap();
        assert!(!unloaded(&hub));
        let done = Box::new(Reported {
            state: "done".to_owned(),
            ..Reported::default()
        });
        let t0 = now();
        hub.apply(event("a", 3, EventKind::State(done.clone())));
        hub.apply(event("a", 4, EventKind::State(done)));
        let replayed = |hub: &Hub, cursor: &str| match hub.subscribe("a", cursor).unwrap().0 {
            Resume::Replay(outs) => Some(outs.iter().map(|o| o.rev).collect::<Vec<_>>()),
            Resume::Reset => None,
        };

        hub.unload(t0 + REPLAY - 1_000);
        assert!(!unloaded(&hub));
        let revs = replayed(&hub, &before.cursor).unwrap();
        assert!(revs.len() == 2 && revs[0] < revs[1], "{revs:?}");

        let row = json!(hub.list());
        hub.unload(t0 + IDLE + REPLAY);
        assert!(unloaded(&hub));
        assert_eq!(json!(hub.list()), row);
        let after = hub.slice("a", None, 10, 0).unwrap();
        assert_eq!(json!(after.items), json!(before.items));
        assert_eq!(after.turn.state, "done");
        assert_eq!(replayed(&hub, &before.cursor), None);
        assert_eq!(replayed(&hub, &after.cursor), Some(vec![]));
    }

    #[test]
    fn an_older_ask_this_version_cannot_read_comes_with_a_page_before_and_after_the_chat_loads() {
        let dir = scratch("waiting-cold");
        let kind = json!({ "id": 1, "at": 1, "kind": "retina", "waits": true });
        let config = json!({ "id": 1, "at": 1, "kind": "approval", "tool": "config", "form": "config",
            "options": [], "waits": true, "card": { "kind": "retina", "item": 1 } });
        let note = json!({ "id": 2, "at": 2, "kind": "note", "text": "hi" });
        for (id, ask) in [("kind", kind), ("config", config)] {
            seed(&dir, id, &format!("{ask}\n{note}\n"));
        }
        let hub = hub(&dir);
        for id in ["kind", "config"] {
            let unloaded = || lock(&hub.entry(id).unwrap()).unloaded.is_some();
            let waiting = || hub.slice(id, None, 1, 0).unwrap().waiting.map(|i| i.id);
            assert!(unloaded(), "{id}");
            assert_eq!(waiting(), Some(1), "{id} cold");
            hub.slice(id, Some(2), 0, 0).unwrap();
            assert!(!unloaded(), "{id}");
            assert_eq!(waiting(), Some(1), "{id} loaded");
        }
    }
}
