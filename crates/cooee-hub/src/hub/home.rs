use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::SystemTime,
};

use cooee_core::{
    StoreError, Summary,
    agents::{self, Agent},
};
use tokio::sync::broadcast;

use super::glance::glance;
use super::{Hub, live::Live, lock, rooms};

type Stamp = Vec<(PathBuf, Option<(SystemTime, u64)>)>;

pub(super) struct Home {
    personas: Mutex<(Stamp, Arc<Vec<Agent>>)>,
    rows: Mutex<BTreeMap<String, Row>>,
    tx: broadcast::Sender<()>,
}

#[derive(Clone, PartialEq)]
struct Row {
    summary: Summary,
    speaker: String,
    ask: Option<(String, String, String)>,
    member: bool,
}

fn row(live: &Live) -> Row {
    let g = live.unloaded.clone().unwrap_or_else(|| glance(live));
    let meta = &live.meta;
    Row {
        summary: Summary {
            id: meta.id.clone(),
            title: meta.title.clone(),
            agent: meta.agent.clone(),
            account: meta.account.clone(),
            profile: meta.profile.clone(),
            persona: String::new(),
            persona_name: String::new(),
            persona_role: agents::Role::default(),
            folder: meta.folder.clone().unwrap_or_default(),
            state: live.chat.turn.state.clone(),
            note: live.chat.turn.note.clone(),
            last: g.last,
            at: g.at,
            unread: g.unseen > 0,
            unseen: g.unseen,
            archived: meta.archived,
            setup: meta.setup,
            routine: g.routine,
            members: rooms::seated(meta),
            asked_by: meta.asked_by.clone(),
            past: meta.past.clone(),
            muted: meta.muted,
        },
        speaker: g.speaker,
        ask: g.ask,
        member: !meta.room.is_empty(),
    }
}

impl Home {
    pub(super) fn new(threads: &BTreeMap<String, Arc<Mutex<Live>>>) -> Self {
        let rows = threads.iter().map(|(id, l)| (id.clone(), row(&lock(l))));
        Self {
            personas: Mutex::default(),
            rows: Mutex::new(rows.collect()),
            tx: broadcast::channel(16).0,
        }
    }

    pub(super) fn forget(&self, id: &str) {
        if lock(&self.rows).remove(id).is_some() {
            self.tx.send(()).ok();
        }
    }
}

impl Hub {
    /// The owner's personas, listed again only when one of the files they are read from changed.
    pub fn personas(&self) -> Arc<Vec<Agent>> {
        let (config, data) = (self.config_dir(), &self.data);
        let stamp = agents::stamp(config, data);
        let mut cached = lock(&self.home.personas);
        if cached.0 != stamp {
            *cached = (stamp, Arc::new(agents::list(config, data)));
            self.home.tx.send(()).ok();
        }
        Arc::clone(&cached.1)
    }

    /// One message each time a row of [`Hub::list`] may have changed.
    #[must_use]
    pub fn home(&self) -> broadcast::Receiver<()> {
        self.home.tx.subscribe()
    }

    pub(super) fn relist(&self, live: &Live) {
        let row = row(live);
        let mut rows = lock(&self.home.rows);
        if rows.get(&live.meta.id) != Some(&row) {
            rows.insert(live.meta.id.clone(), row);
            self.home.tx.send(()).ok();
        }
    }

    pub(super) fn save(&self, live: &Live) -> Result<(), StoreError> {
        self.store.save(&live.meta)?;
        self.relist(live);
        Ok(())
    }

    /// The thread list, newest first, from each thread's kept row: no thread's lock is taken.
    #[must_use]
    pub fn list(&self) -> Vec<Summary> {
        let personas = self.personas();
        let kept: Vec<Row> = lock(&self.home.rows).values().cloned().collect();
        let mut asks = Vec::new();
        let mut rows: Vec<Summary> = kept
            .into_iter()
            .filter_map(|r| {
                if r.member {
                    asks.extend(r.ask);
                    return None;
                }
                let mut s = r.summary;
                if let Some(p) = personas.iter().find(|p| p.id == s.profile) {
                    (s.persona, s.persona_name, s.persona_role) =
                        (p.id.clone(), p.name.clone(), p.role);
                }
                s.last = rooms::said(personas.as_slice(), &r.speaker, s.last);
                Some(s)
            })
            .collect();
        for (room, persona, tool) in asks {
            let Some(row) = rows.iter_mut().find(|r| r.id == room) else {
                continue;
            };
            let name = personas.iter().find(|p| p.id == persona);
            let name = name.map_or(persona.as_str(), |p| p.name.as_str());
            row.last = format!("{name}: {tool} waiting");
            row.unseen += 1;
            row.unread = true;
        }
        rows.sort_by_key(|r| std::cmp::Reverse(r.at));
        rows
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use cooee_core::shed_proto::{ApprovalOption, EventKind, Reported};
    use cooee_core::{Config, Shed};
    use serde_json::json;

    use super::super::tests::{ask, event, hub, scratch, seed, text};
    use super::super::*;

    #[test]
    fn a_reply_ends_the_rows_turn() {
        let dir = scratch("reply-ends");
        seed(&dir, "t", "");
        let hub = hub(&dir);
        let working = Reported {
            state: "working".to_owned(),
            ..Reported::default()
        };
        hub.apply(event("t", 1, EventKind::State(Box::new(working))));
        assert_eq!(hub.list()[0].state, "working");
        let reply = EventKind::Reply {
            text: "Done.".to_owned(),
            stop_reason: "end_turn".to_owned(),
        };
        hub.apply(event("t", 2, reply));
        assert_eq!(hub.list()[0].state, "done");
    }

    #[test]
    fn a_thread_with_no_messages_sends_no_age() {
        let dir = scratch("no-age");
        seed(&dir, "empty", "");
        let hub = hub(&dir);
        let rows = json!(hub.list());
        assert_eq!(rows[0]["id"], "empty");
        assert!(rows[0].get("at").is_none(), "{rows}");
    }

    #[test]
    fn a_mute_is_kept_and_listed_until_unmuted() {
        let dir = scratch("mute");
        seed(&dir, "t", "");
        let first = hub(&dir);
        first.mute("t", 9_000).unwrap();
        assert_eq!(json!(first.list())[0]["muted"], 9_000);
        assert_eq!(hub(&dir).thread("t").unwrap().0.muted, 9_000);
        first.mute("t", 0).unwrap();
        assert!(json!(first.list())[0].get("muted").is_none());
    }

    #[test]
    fn a_hundred_lists_with_nothing_changed_read_no_persona_file_after_the_first() {
        let dir = scratch("personas-kept");
        let toml = dir.join("config/agents/ada/agent.toml");
        fs::create_dir_all(toml.parent().unwrap()).unwrap();
        fs::write(&toml, "name = \"Ada\"\nagent = \"x\"\nmain = \"a\"\n").unwrap();
        let meta = json!({ "format": 1, "thread": { "id": "a", "title": "a", "messages": [], "terminal": "cooee-a", "profile": "ada" } });
        fs::write(dir.join("data/threads/a.json"), meta.to_string()).unwrap();
        fs::write(dir.join("data/threads/a.jsonl"), "").unwrap();
        let shed = Shed::new(Some(&dir.join("no-shed-dir")));
        let config = Config {
            path: Some(dir.join("config/config.toml")),
            approval_expiry_minutes: 0,
            ..Config::default()
        };
        let hub = Hub::open(Seed {
            shed,
            providers: cooee_core::Providers::default(),
            data: &dir.join("data"),
            config: &config,
        })
        .unwrap();
        let name = |hub: &Hub| hub.list()[0].persona_name.clone();
        assert_eq!(name(&hub), "Ada");
        let was = fs::metadata(&toml).unwrap().modified().unwrap();
        let stamped = |text: &str, at| {
            let new = toml.with_extension("new");
            fs::write(&new, text).unwrap();
            let file = fs::File::options().write(true).open(&new).unwrap();
            file.set_modified(at).unwrap();
            fs::rename(&new, &toml).unwrap();
        };
        stamped("name = \"Bob\"\nagent = \"x\"\nmain = \"a\"\n", was);
        for _ in 0..100 {
            assert_eq!(name(&hub), "Ada", "an unchanged stamp read the file again");
        }
        stamped(
            "name = \"Cyd\"\nagent = \"x\"\nmain = \"a\"\n",
            was + Duration::from_secs(1),
        );
        assert_eq!(name(&hub), "Cyd");
    }

    #[test]
    fn an_approval_in_a_background_thread_tells_home_at_once() {
        let dir = scratch("home-told");
        seed(&dir, "bg", "");
        seed(&dir, "fg", "");
        let hub = hub(&dir);
        hub.personas();
        let mut home = hub.home();
        hub.apply(event("bg", 1, text("w")));
        while home.try_recv().is_ok() {}
        hub.apply(event("bg", 2, text("w")));
        assert!(home.try_recv().is_err(), "an unchanged row told home");
        let option = ApprovalOption {
            id: "once".into(),
            name: "Allow once".into(),
            kind: "allow_once".into(),
        };
        let (tool, options) = ("Edit a.rs".to_owned(), vec![option]);
        hub.apply(event("bg", 3, ask(String::new(), tool, options, None)));
        assert!(home.try_recv().is_ok(), "the approval did not tell home");
        let row = hub.list().into_iter().find(|r| r.id == "bg").unwrap();
        assert_eq!((row.last.as_str(), row.unseen), ("Edit a.rs", 1));
    }
}
