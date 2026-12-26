use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use cooee_core::{
    Body, Calls as _, Change, Item, Kind, ShedError, history,
    shed_proto::{self, AcpSession},
};

use super::{Hub, HubError, LABEL, Recipe, live::Live, lock, now, outside};

impl Hub {
    /// "Use a folder…" (#86): thread `id`'s later turns run in `folder` (inside a root), as `relaunch` says.
    pub fn attach(&self, id: &str, folder: &Path, recipe: &Recipe) -> Result<Item, HubError> {
        let folder = self.allowed(folder).ok_or_else(|| outside(folder))?;
        let (_, agent) = self.idle(id)?;
        self.relaunch(id, &folder, (&agent, recipe), None)
    }

    /// Switches thread `id` to ACP agent `agent` (#503) and `recipe`'s account (#76): a new session gets its brief and a handoff of the thread so far, as `relaunch` says; the thread keeps its id.
    pub fn switch(&self, id: &str, agent: &str, recipe: &Recipe) -> Result<Item, HubError> {
        let (folder, was) = self.idle(id)?;
        if was == agent && lock(&*self.live(id)?).meta.account == recipe.account {
            return Err(HubError::Refused(format!("it already runs on {agent}")));
        }
        let handoff = history::handoff(&self.store, id, 4_000)?;
        self.relaunch(id, &folder, (agent, recipe), Some(&handoff))
    }

    pub(super) fn idle(&self, id: &str) -> Result<(PathBuf, String), HubError> {
        let live = self.live(id)?;
        let l = lock(&live);
        if busy(&l) {
            return Err(under_way());
        }
        let folder = l.meta.folder.clone();
        Ok((
            folder.unwrap_or_else(|| self.scratch.join(id)),
            l.meta.agent.clone(),
        ))
    }

    pub(super) fn start_terminal(
        &self,
        id: &str,
        (terminal, folder): (&str, &Path),
        agent: &str,
        recipe: &Recipe,
    ) -> Result<AcpSession, HubError> {
        let labels = BTreeMap::from([
            (LABEL.to_owned(), "1".to_owned()),
            (format!("{LABEL}.thread"), id.to_owned()),
        ]);
        let launch = self.mcp_launch(id, recipe)?;
        let cmd = self.adapter(agent);
        let run = (agent, cmd.as_slice());
        self.shed
            .run_acp(terminal, run, folder, &labels, &launch)
            .and_then(|_| self.shed.ready(terminal, super::start::READY))
            .map_err(|e| self.start_failed(agent, terminal, e))
    }

    fn relaunch(
        &self,
        id: &str,
        folder: &Path,
        (agent, recipe): (&str, &Recipe),
        handoff: Option<&str>,
    ) -> Result<Item, HubError> {
        let live = self.live(id)?;
        let old = {
            let l = lock(&live);
            if l.meta.closed {
                return Err(HubError::Refused(
                    "only an open chat of your own can move".to_owned(),
                ));
            }
            l.meta.terminal.clone()
        };
        let terminal = format!("cooee-{id}-{:x}", now());
        let session = self.start_terminal(id, (&terminal, folder), agent, recipe)?;
        let mut live = lock(&live);
        if busy(&live) || live.meta.closed || live.meta.terminal != old {
            drop(live);
            self.discard(&terminal);
            return Err(under_way());
        }
        let was = live.meta.folder.clone();
        let was = was.unwrap_or_else(|| self.scratch.join(id));
        let story = story(&live, &was, folder, handoff);
        let handover = format!("{}\n\n{story}", recipe.instructions.trim_end());
        handover.trim_start().clone_into(&mut live.meta.handover);
        live.meta.skills.clone_from(&recipe.skills);
        live.meta.terminal.clone_from(&terminal);
        self.retarget(&old, &terminal);
        let text = moved_line(&mut live, folder, (agent, recipe), handoff.is_some());
        if was != folder {
            live.meta.folder = Some(folder.to_owned());
        }
        self.save(&live)?;
        let item = live.chat.push(now(), 0, Body::Note { text });
        live.publish(self, vec![Change::Item(item.clone())])?;
        drop(live);
        if let Err(e) = self.settle(id, &terminal, &session) {
            cooee_core::note!("cooee: {id}: model: {e}");
        }
        self.discard(&old);
        Ok(item)
    }

    pub(super) fn reattach(&self) -> Result<Option<u64>, ShedError> {
        self.shed.hello()?;
        self.discard_kept();
        let mut since: Option<u64> = None;
        let followed = |l: &Live| {
            !l.meta.closed
                && l.meta.kind != Kind::Room
                && !matches!(l.chat.turn.state.as_str(), "ended" | "unconnected")
        };
        for live in self.all() {
            let terminal = {
                let l = lock(&live);
                if !followed(&l) {
                    continue;
                }
                l.meta.terminal.clone()
            };
            let got = self.shed.get(&terminal);
            self.warm(&live).ok();
            let mut live = lock(&live);
            if !followed(&live) || live.meta.terminal != terminal {
                continue;
            }
            if let Err(e) = self.load(&mut live) {
                cooee_core::note!("cooee: {e}");
                continue;
            }
            let changes = match got {
                Ok(t) if super::terminal_alive(&t) => {
                    since = Some(since.map_or(live.applied, |s| s.min(live.applied)));
                    let r = t.reported.unwrap_or_default();
                    let closed = live.chat.reported(&r.state, r.note);
                    live.proof.untaken &= live.unproven();
                    live.chat.turn.context = None;
                    if let Some(s) = &t.session {
                        live.chat.turn.apply_session(s);
                    }
                    closed
                }
                Ok(_) => live.chat.ended(now(), 0, "The agent stopped.".to_owned()),
                Err(e) if e.code() == Some(shed_proto::ErrorCode::NoSuchTerminal) => live
                    .chat
                    .ended(now(), 0, "The agent is gone (shed restarted).".to_owned()),
                Err(e) if e.code() == Some(shed_proto::ErrorCode::NoLink) => Vec::new(),
                Err(e) => return Err(e),
            };
            let was = live.was.clone();
            let done = live.publish(self, changes).map_err(HubError::from);
            let seat = (live.meta.room.clone(), live.meta.profile.clone());
            let why = live.failure(&was).filter(|_| !seat.0.is_empty());
            drop(live);
            let lost = why.map_or(Ok(()), |why| self.failed(&seat.0, &seat.1, &why));
            let done = done.and(lost);
            if let Err(e) = done {
                cooee_core::note!("cooee: {e}");
            }
        }
        Ok(since)
    }
}

impl Hub {
    pub(super) fn retarget(&self, old: &str, terminal: &str) {
        let mut terminals = lock(&self.terminals);
        let me = terminals.remove(old);
        terminals.extend(me.map(|l| (terminal.to_owned(), l)));
    }
}

fn busy(live: &Live) -> bool {
    matches!(
        live.chat.turn.state.as_str(),
        "working" | "connecting" | "blocked"
    )
}

fn under_way() -> HubError {
    HubError::Refused("a turn is under way: stop it first".to_owned())
}

fn last_turns(items: &[Item]) -> String {
    let turns: Vec<String> = items
        .iter()
        .filter_map(|i| match &i.body {
            Body::You { text, .. } => Some(format!("Owner: {text}")),
            Body::Agent { text, .. } => Some(format!("You: {text}")),
            _ => None,
        })
        .collect();
    let from = turns.len().saturating_sub(6);
    turns.get(from..).unwrap_or_default().join("\n\n")
}

fn short(folder: &Path) -> String {
    if folder.as_os_str().is_empty() {
        return "scratch".to_owned();
    }
    let home = cooee_core::env_var("HOME").map(PathBuf::from);
    let homes = home
        .iter()
        .flat_map(|h| [h.clone(), h.canonicalize().unwrap_or_default()]);
    let homes = homes.filter(|h| h.has_root());
    let rest = homes
        .into_iter()
        .find_map(|h| folder.strip_prefix(h).ok().map(Path::to_path_buf));
    match rest {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => folder.display().to_string(),
    }
}

fn story(live: &Live, was: &Path, folder: &Path, handoff: Option<&str>) -> String {
    handoff.map_or_else(
        || {
            format!(
                "This chat moved from {} to {}, where you now run; what it made before is still there. Its last turns:\n\n{}",
                was.display(),
                folder.display(),
                last_turns(&live.chat.items)
            )
        },
        str::to_owned,
    )
}

fn moved_line(
    live: &mut Live,
    folder: &Path,
    (agent, recipe): (&str, &Recipe),
    switched: bool,
) -> String {
    if switched {
        agent.clone_into(&mut live.meta.agent);
        live.meta.account.clone_from(&recipe.account);
        (live.meta.model, live.meta.effort) = (recipe.model.clone(), recipe.effort.clone());
        let on = Some(recipe.account.as_str()).filter(|a| !a.is_empty());
        let on = on.map_or_else(|| agent.to_owned(), |a| format!("{agent} · {a}"));
        format!("now on {on} · later turns run there")
    } else {
        format!("now in {} · later turns run here", short(folder))
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, thread};

    use cooee_core::shed_proto::Method;
    use serde_json::json;

    use super::super::{
        lock,
        tests::{hub, hub_on, scratch, seed, until},
    };

    #[test]
    fn a_chat_with_a_turn_under_way_cant_move_to_a_folder() {
        let dir = scratch("attach-busy");
        seed(&dir, "busy", "");
        let hub = hub(&dir);
        lock(&hub.areas.folders.roots).push(dir.clone());
        "working".clone_into(&mut lock(&hub.live("busy").unwrap()).chat.turn.state);
        let moved = hub.attach("busy", &dir, &super::super::Recipe::default());
        assert!(
            matches!(&moved, Err(super::super::HubError::Refused(w)) if w.contains("under way")),
            "{:?}",
            moved.err()
        );
    }

    #[test]
    fn a_stored_open_workflow_thread_is_closed_and_archived_with_no_shed_call() {
        let dir = scratch("retire-workflow");
        seed(&dir, "mine", "");
        let open = json!({ "format": 2, "thread": { "id": "old", "title": "cooee #33", "messages": [], "terminal": "drover-33", "workflow": { "source": "drover", "group": "cooee", "item": "#33" } } });
        fs::write(dir.join("data/threads/old.json"), open.to_string()).unwrap();
        let server = shed_client::fake::Server::start().unwrap();
        let hub = hub_on(&dir, &server);
        let old = hub.store.load("old").unwrap();
        assert!(old.closed && old.archived, "{old:?}");
        assert!(hub.reattach().is_ok());
        let seen = server.seen();
        assert!(
            seen.iter().all(|(_, p)| p["name"] != "drover-33"),
            "{seen:?}"
        );
    }

    #[test]
    fn a_reattach_keeps_a_failed_start_unconnected_saying_why() {
        let dir = scratch("reattach-unconnected");
        seed(&dir, "failed", "");
        seed(&dir, "open", "");
        seed(&dir, "starting", "");
        let server = shed_client::fake::Server::start().unwrap();
        let hub = hub_on(&dir, &server);
        {
            let live = hub.live("failed").unwrap();
            let mut l = lock(&live);
            "unconnected".clone_into(&mut l.chat.turn.state);
            l.chat.turn.note = Some("fake stopped: signed out".to_owned());
        }
        assert!(hub.reattach().is_ok());
        assert_eq!(hub.thread("open").unwrap().1.state, "ended");
        let turn = hub.thread("failed").unwrap().1;
        assert_eq!(
            (turn.state.as_str(), turn.note.as_deref()),
            ("unconnected", Some("fake stopped: signed out"))
        );

        let live = hub.live("starting").unwrap();
        "connecting".clone_into(&mut lock(&live).chat.turn.state);
        let asked = || {
            let seen = server.seen().into_iter();
            seen.filter(|(m, p)| *m == Method::Get && p["name"] == "cooee-starting")
                .count()
        };
        let before = asked();
        server.hold(Method::Get, Some("cooee-starting"));
        thread::scope(|s| {
            let reattach = s.spawn(|| hub.reattach().is_ok());
            until(|| asked() > before);
            let mut l = lock(&live);
            "unconnected".clone_into(&mut l.chat.turn.state);
            l.chat.turn.note = Some("fake stopped: signed out".to_owned());
            drop(l);
            server.release(Method::Get, Some("cooee-starting"));
            assert!(reattach.join().unwrap());
        });
        let turn = hub.thread("starting").unwrap().1;
        assert_eq!(
            (turn.state.as_str(), turn.note.as_deref()),
            ("unconnected", Some("fake stopped: signed out"))
        );
    }
}
