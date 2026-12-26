use std::{
    mem,
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::Duration,
};

use cooee_core::{
    Change, First, Queued, ShedError,
    logins::Logins,
    shed_proto::{ErrorCode, TerminalInfo},
};

use super::Recipe;
use crate::{
    hub::{Hub, HubError, Upload, live::Live, lock},
    recipe::again,
};

const SETTLE: Duration = Duration::from_millis(20);

#[derive(Clone, Copy)]
pub(super) enum Begin {
    New,
    Retry,
    Left,
}

fn why(e: &HubError, agent: &str, name: &str) -> String {
    let limited = match e {
        HubError::Shed(s) => cooee_core::Shed::all_limited(s),
        _ => None,
    };
    limited.unwrap_or_else(|| format!("{name} stopped: {}", e.to_string().replace(agent, name)))
}

fn unreachable(e: &HubError) -> bool {
    matches!(e, HubError::Shed(s) if s.code().is_none())
}

fn prompts<'a>(first: &'a mut First, random_id: &str) -> &'a mut Vec<String> {
    if first.message.random_id == random_id {
        &mut first.tried
    } else {
        &mut first.others
    }
}

impl Live {
    pub(in crate::hub) fn pending(&self) -> Option<&Queued> {
        self.meta.first.as_ref().map(|f| &f.message)
    }

    pub(in crate::hub) fn left_off(&mut self) {
        let Some(first) = self.meta.first.as_ref().filter(|_| !self.meta.closed) else {
            return;
        };
        let turn = &mut self.chat.turn;
        let failed = first.failed.as_ref().filter(|_| first.tried.is_empty());
        let state = failed.map_or("connecting", |_| "unconnected");
        state.clone_into(&mut turn.state);
        turn.note = failed.cloned();
        self.reach.left = failed.is_none();
        self.was.clone_from(&turn.state);
    }

    fn opening(&self) -> bool {
        let busy = self.reach.left || self.reach.starting;
        self.pending().is_some() && (busy || self.chat.turn.state == "connecting")
    }

    fn over(&self, how: Begin) -> bool {
        self.meta.closed
            || match how {
                Begin::Left => !self.reach.left,
                Begin::Retry => self.opening(),
                Begin::New => self.opening() || self.begun(),
            }
    }

    fn begun(&self) -> bool {
        let first = self.meta.first.as_ref();
        let failed = first.is_some_and(|f| f.failed.is_some());
        failed || self.doubtful() || self.chat.turn.state == "unconnected"
    }

    pub(in crate::hub) fn not_first(&self, random_id: &str) -> Result<(), HubError> {
        if self.pending().is_some_and(|q| q.random_id == random_id) {
            let why = "that message waits for its chat to start".to_owned();
            return Err(HubError::Stale(why));
        }
        Ok(())
    }

    pub(in crate::hub) fn still_waits(
        &mut self,
        shown: Option<String>,
        mut changes: Vec<Change>,
    ) -> Vec<Change> {
        let Some(first) = self.meta.first.as_ref().filter(|_| !self.meta.closed) else {
            return changes;
        };
        let turn = &mut self.chat.turn;
        let over = matches!(turn.state.as_str(), "done" | "idle");
        let failed = !self.reach.left && !self.reach.starting;
        if failed && turn.state != "unconnected" {
            "unconnected".clone_into(&mut turn.state);
            turn.note = first.failed.clone().or(shown);
        } else if !failed && over {
            "connecting".clone_into(&mut turn.state);
        } else {
            return changes;
        }
        changes.retain(|c| !matches!(c, Change::State(_)));
        changes.push(Change::State(turn.clone()));
        changes
    }

    pub(in crate::hub) fn ambiguous(&self, prompt: &str) -> bool {
        let first = self.meta.first.as_ref();
        self.tried(prompt) && first.is_some_and(|f| f.others.iter().any(|o| o == prompt))
    }

    pub(in crate::hub) fn tried(&self, prompt: &str) -> bool {
        let first = self.meta.first.as_ref();
        first.is_some_and(|f| f.tried.iter().any(|t| t == prompt))
    }

    pub(in crate::hub) fn doubtful(&self) -> bool {
        let first = self.meta.first.as_ref();
        first.is_some_and(|f| !f.tried.is_empty())
    }

    pub(in crate::hub) fn untold(&self, got: &Result<TerminalInfo, ShedError>) -> bool {
        self.opening()
            && match got {
                Ok(_) => true,
                Err(e) => matches!(
                    e.code(),
                    Some(ErrorCode::NoSuchTerminal | ErrorCode::NoLink)
                ),
            }
    }

    pub(in crate::hub) fn unconnected(
        &mut self,
        hub: &Hub,
        why: String,
        lasts: bool,
    ) -> Result<(), HubError> {
        "unconnected".clone_into(&mut self.chat.turn.state);
        self.chat.turn.note = Some(why.clone());
        let turn = Change::State(self.chat.turn.clone());
        self.publish(hub, vec![turn])?;
        if let Some(first) = self.meta.first.as_mut().filter(|_| lasts) {
            first.failed = Some(why);
            hub.save(self)?;
        }
        Ok(())
    }
}

impl Hub {
    pub(in crate::hub) fn first_settled<'a>(
        live: &'a Mutex<Live>,
        random_id: &str,
    ) -> MutexGuard<'a, Live> {
        loop {
            let l = lock(live);
            let again = l.doubtful() && l.not_first(random_id).is_err();
            if !again || l.sending.iter().all(|r| r == random_id) {
                return l;
            }
            drop(l);
            cooee_core::clock::sleep(SETTLE);
        }
    }

    pub(super) fn hold_first(
        &self,
        id: &str,
        (text, random_id, files): (&str, &str, &[Upload]),
        policy: Option<String>,
    ) -> Result<(), HubError> {
        let live = self.live(id)?;
        let lost = |l: &Live| {
            l.pending().is_none() && !l.meta.closed && Self::sent(l, random_id).is_none()
        };
        if !lost(&lock(&live)) {
            return Ok(());
        }
        let files = self.keep(id, files)?;
        let mut l = lock(&live);
        if !lost(&l) {
            return Ok(());
        }
        let message = Queued {
            text: text.to_owned(),
            random_id: random_id.to_owned(),
            files,
            ..Queued::default()
        };
        l.meta.first = Some(First {
            message,
            policy,
            ..First::default()
        });
        Ok(self.save(&l)?)
    }

    pub(in crate::hub) fn trying(
        &self,
        l: &mut Live,
        random_id: &str,
        prompt: &str,
    ) -> Result<(), HubError> {
        let Some(first) = l.meta.first.as_mut() else {
            return Ok(());
        };
        prompts(first, random_id).push(prompt.to_owned());
        Ok(self.save(l)?)
    }

    pub(in crate::hub) fn untried(&self, l: &mut Live, random_id: &str, prompt: &str) {
        let Some(first) = l.meta.first.as_mut() else {
            return;
        };
        let sent = prompts(first, random_id);
        let Some(at) = sent.iter().rposition(|p| p == prompt) else {
            return;
        };
        sent.remove(at);
        if let Err(e) = self.save(l) {
            cooee_core::note!("cooee: {e}");
        }
    }

    pub(crate) fn holds_first(&self, id: &str, random_id: &str) -> bool {
        let live = self.live(id);
        live.is_ok_and(|l| lock(&l).not_first(random_id).is_err())
    }

    pub(in crate::hub) fn finish_starts(self: &Arc<Self>) {
        let Some(logins) = self.logins().filter(|_| self.url.get().is_some()) else {
            return;
        };
        for live in self.all() {
            if let Err(e) = self.finish_start(&live, logins) {
                cooee_core::note!("cooee: {e}");
            }
        }
    }

    fn finish_start(self: &Arc<Self>, live: &Mutex<Live>, logins: &Logins) -> Result<(), HubError> {
        let (id, agent) = {
            let mut l = lock(live);
            if !l.sending.is_empty() || !mem::take(&mut l.reach.left) {
                return Ok(());
            }
            self.load(&mut l)?;
            if l.meta.closed {
                if l.opening() {
                    l.chat.turn.state.clear();
                    self.relist(&l);
                }
                return Ok(());
            }
            if l.doubtful() {
                return l.doubted(self);
            }
            l.reach.left = true;
            (l.meta.id.clone(), l.meta.agent.clone())
        };
        let name = logins.provider_name(&agent);
        let dirs: (&Path, _) = (&self.data, self.config_dir());
        match again(self, logins, dirs, &id) {
            Ok((recipe, _)) => self.open_first(&id, recipe, &name, Begin::Left),
            Err(e) => {
                let mut l = lock(live);
                if !mem::take(&mut l.reach.left) {
                    return Ok(());
                }
                l.unconnected(self, why(&e, &agent, &name), true)
            }
        }
    }

    pub(super) fn open_first(
        self: &Arc<Self>,
        id: &str,
        mut recipe: Recipe,
        name: &str,
        how: Begin,
    ) -> Result<(), HubError> {
        let live = self.live(id)?;
        let (first, agent, fresh) = {
            let mut l = lock(&live);
            let Some(mut first) = l.meta.first.clone().filter(|_| !l.over(how)) else {
                return Ok(());
            };
            l.reach.left = false;
            if first.failed.take().is_some() {
                l.meta.first = Some(first.clone());
                self.save(&l)?;
            }
            let fresh = l.chat.turn.state.is_empty();
            "connecting".clone_into(&mut l.chat.turn.state);
            l.chat.turn.note = None;
            let turn = l.chat.turn.clone();
            l.publish(self, vec![Change::State(turn)])?;
            l.reach.starting = true;
            (first, l.meta.agent.clone(), fresh)
        };
        recipe.launch.policy = first.policy.or(recipe.launch.policy);
        let (hub, id, name) = (Arc::clone(self), id.to_owned(), name.to_owned());
        thread::spawn(move || {
            let done = hub.shed.hello().map_err(HubError::from);
            let done = done.and_then(|()| hub.connect(&id, (fresh, true), first.message, &recipe));
            let mut l = lock(&live);
            l.reach.starting = false;
            let told = match done {
                Ok(()) if l.chat.turn.state == "connecting" => {
                    "working".clone_into(&mut l.chat.turn.state);
                    let turn = l.chat.turn.clone();
                    let told = l.publish(&hub, vec![Change::State(turn)]);
                    told.map_err(HubError::from)
                }
                Ok(()) => return,
                Err(_) if l.pending().is_none() => return,
                Err(e) => l.unconnected(&hub, why(&e, &agent, &name), !unreachable(&e)),
            };
            if let Err(e) = told {
                cooee_core::note!("cooee: {e}");
            }
        });
        Ok(())
    }
}
