use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
};

use cooee_core::{
    Body, Chat, Item, Providers, Store, StoreError, Thread, agents::AUTO, api::RoomAsk,
};

use super::{glance::summary, live::Live, lock};

pub(super) type Threads = BTreeMap<String, Arc<Mutex<Live>>>;
pub(super) type Terminals = HashMap<String, Arc<Mutex<Live>>>;

pub(super) fn stored(
    store: &Store,
    providers: &Providers,
) -> Result<(Threads, Terminals), StoreError> {
    let (mut threads, mut terminals) = (Threads::new(), Terminals::new());
    let mut asks = Vec::new();
    for id in store.ids()? {
        let (live, open) = match read(store, providers, &id) {
            Ok(read) => read,
            Err(e) => {
                cooee_core::note!("cooee: left out chat {id}, which can't be read: {e}");
                continue;
            }
        };
        asks.extend(open);
        let terminal = live.meta.terminal.clone();
        let live = Arc::new(Mutex::new(live));
        terminals.insert(terminal, Arc::clone(&live));
        threads.insert(id, live);
    }
    for (room, ask) in asks {
        if let Some(room) = threads.get(&room) {
            lock(room).ask_again(ask);
        }
    }
    Ok((threads, terminals))
}

fn read(
    store: &Store,
    providers: &Providers,
    id: &str,
) -> Result<(Live, Vec<(String, RoomAsk)>), StoreError> {
    let mut meta = store.load(id)?;
    if let Some(first) = &meta.first {
        let same = |i: &Item| matches!(&i.body, Body::You { random_id, .. } if *random_id == first.message.random_id);
        if store.items(id)?.iter().any(same) {
            meta.first = None;
            store.save(&meta)?;
        }
    }
    if ["", "System default"].contains(&meta.account.as_str()) {
        let signs_in = providers.for_agent(&meta.agent).is_some();
        if signs_in { AUTO } else { "" }.clone_into(&mut meta.account);
    }
    let (items, unseen) = store.glance(id, meta.read.unwrap_or(0))?;
    let asks = open_asks(&meta, &items);
    let mut live = Live::new(meta, Chat::default());
    live.unloaded = Some(summary(&live.meta, &items, unseen));
    live.left_off();
    Ok((live, asks))
}

fn open_asks(meta: &Thread, items: &[Item]) -> Vec<(String, RoomAsk)> {
    if meta.room.is_empty() || meta.closed {
        return Vec::new();
    }
    let asked = items.iter().rfind(|i| matches!(i.body, Body::You { .. }));
    let asked = asked.map_or(0, |i| i.id);
    let open = items.iter().filter(|i| i.id > asked && i.waits());
    open.map(|item| {
        let ask = RoomAsk {
            member: meta.profile.clone(),
            session: meta.id.clone(),
            item: item.clone(),
        };
        (meta.room.clone(), ask)
    })
    .collect()
}
