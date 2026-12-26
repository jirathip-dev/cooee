use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use cooee_core::{Body, Calls as _, Change, Kind, Launch, ShedError, shed_proto::AcpSession};

use super::{
    Hub, HubError, LABEL, Recipe,
    away::{self, machine},
    live::Live,
    lock, now,
};

const FRESH: &str = "The agent started again fresh: it couldn't pick up where it left off.";

pub(super) fn not_started(e: &HubError) -> String {
    format!("The agent couldn't start again: {e}")
}

impl Hub {
    /// Starts chat `id`'s agent again once it is gone or stopped (#613), same persona and folder, as `recipe` says: it resumes the agent's last session when the agent can, else starts fresh with one line saying so.
    pub fn restart(&self, id: &str, recipe: &Recipe) -> Result<(), HubError> {
        let live = self.live(id)?;
        {
            let l = lock(&live);
            let m = &l.meta;
            if m.closed || m.kind == Kind::Room || !m.room.is_empty() {
                return Err(HubError::Refused(
                    "only an open chat of your own can restart".to_owned(),
                ));
            }
        }
        self.start_again(id, recipe, &live, true)
            .map(|_| ())
            .inspect_err(|e| self.restart_failed(&live, e))
    }

    pub fn resume(&self, id: &str, recipe: &Recipe) -> Result<bool, HubError> {
        let live = self.live(id)?;
        self.start_again(id, recipe, &live, false)
    }

    pub(super) fn start_again(
        &self,
        id: &str,
        recipe: &Recipe,
        live: &Mutex<Live>,
        fallback: bool,
    ) -> Result<bool, HubError> {
        let (was, starts) = {
            let l = lock(live);
            (l.meta.terminal.clone(), Arc::clone(&l.reach.starts))
        };
        let _one = lock(&starts);
        lock(live).reach.restarting = true;
        let started = self.start_anew((id, &was), recipe, live, fallback);
        lock(live).reach.restarting = false;
        started
    }

    fn start_anew(
        &self,
        (id, was): (&str, &str),
        recipe: &Recipe,
        live: &Mutex<Live>,
        fallback: bool,
    ) -> Result<bool, HubError> {
        let (old, agent, folder, session, refused) = {
            let l = lock(live);
            let m = &l.meta;
            let folder = m.folder.clone().unwrap_or_else(|| self.scratch.join(id));
            let session = Some(m.session.clone()).filter(|s| !s.is_empty());
            let refused = m.terminal == was
                && machine(&m.terminal).is_some()
                && away::key_ended(&l.chat.items);
            (
                m.terminal.clone(),
                m.agent.clone(),
                folder,
                session,
                refused,
            )
        };
        self.discard_first(&old);
        if !refused && (self.shed.get(&old)).is_ok_and(|t| super::terminal_alive(&t)) {
            return Ok(true);
        }
        if !fallback && session.is_none() {
            return Ok(false);
        }
        self.shed.hello()?;
        self.make_folder(&old, &folder)?;
        let (launch, labels) = self.restart_launch((id, &old), recipe)?;
        let cmd = self.adapter(&agent);
        let stamp = now();
        let start = |resume: Option<String>, tail: &str| {
            let terminal = format!("cooee-{id}-{stamp:x}{tail}");
            let terminal = self.terminal(terminal, machine(&old).is_some());
            let launch = Launch {
                resume,
                ..launch.clone()
            };
            let run = (agent.as_str(), cmd.as_slice());
            let started = self.shed.run_acp(&terminal, run, &folder, &labels, &launch);
            let ready = started.and_then(|_| self.shed.ready(&terminal, super::start::READY));
            let ready = ready.map_err(|e| self.start_failed(&agent, &terminal, e));
            ready.map(|s| (terminal, s))
        };
        let resumed = session.and_then(|s| start(Some(s), "").ok());
        let (terminal, ready) = match resumed.clone() {
            Some(done) => done,
            None if fallback => start(None, "f")?,
            None => return Ok(false),
        };
        if !self.restarted(live, (&old, &terminal), resumed.is_none().then_some(recipe))? {
            self.discard(&terminal);
            return Ok(true);
        }
        if let Err(e) = self.settle(id, &terminal, &ready) {
            cooee_core::note!("cooee: {id}: model: {e}");
        }
        self.discard(&old);
        Ok(true)
    }

    pub(super) fn start_failed(&self, agent: &str, terminal: &str, e: ShedError) -> HubError {
        let code = self.shed.get(terminal).ok().and_then(|t| t.exit);
        let said = code.and_then(|c| self.exit_said(agent, terminal, c));
        self.discard(terminal);
        said.map_or_else(|| away::said(e.into()), HubError::Refused)
    }

    pub(super) fn ready_unless_exited(
        &self,
        agent: &str,
        terminal: &str,
    ) -> Result<AcpSession, HubError> {
        let ready = self.shed.ready(terminal, super::start::READY);
        ready.map_err(|e| match self.shed.get(terminal) {
            Ok(t) if t.exit.is_some() => self.start_failed(agent, terminal, e),
            _ => e.into(),
        })
    }

    pub(super) fn exit_said(&self, agent: &str, terminal: &str, code: i32) -> Option<String> {
        let screen = self.shed.screen(terminal).ok()?;
        let line = screen.lines().map(str::trim).rfind(|l| !l.is_empty())?;
        let home = cooee_core::env_var("HOME").map(|h| h.to_string_lossy().into_owned());
        let line = home
            .filter(|h| h.len() > 1)
            .map_or_else(|| line.to_owned(), |h| line.replace(&h, "~"));
        Some(format!("{agent} exited ({code}): {line}"))
    }

    fn restart_failed(&self, live: &Mutex<Live>, e: &HubError) {
        if let Err(e) = lock(live).note(self, not_started(e)) {
            cooee_core::note!("cooee: {e}");
        }
    }

    fn restart_launch(
        &self,
        (id, old): (&str, &str),
        recipe: &Recipe,
    ) -> Result<(Launch, BTreeMap<String, String>), HubError> {
        let launch = self.mcp_launch((id, old), recipe)?;
        let labels = BTreeMap::from([
            (LABEL.to_owned(), "1".to_owned()),
            (format!("{LABEL}.thread"), id.to_owned()),
        ]);
        Ok((launch, labels))
    }

    fn restarted(
        &self,
        live: &Mutex<Live>,
        (old, terminal): (&str, &str),
        fresh: Option<&Recipe>,
    ) -> Result<bool, HubError> {
        let mut l = lock(live);
        if l.meta.closed || l.meta.terminal != old {
            return Ok(false);
        }
        l.applied = 0;
        terminal.clone_into(&mut l.meta.terminal);
        self.retarget(old, terminal);
        let mut changes = Vec::new();
        if let Some(recipe) = fresh {
            l.meta.session.clear();
            l.meta.skills.clone_from(&recipe.skills);
            recipe.instructions.trim().clone_into(&mut l.meta.handover);
            let note = Body::Note {
                text: FRESH.to_owned(),
            };
            changes.push(Change::Item(l.chat.push(now(), 0, note)));
        }
        self.save(&l)?;
        let shown = l.chat.turn.note.take();
        l.chat.turn.report("done", None);
        changes.extend(self.overtake(&mut l));
        changes.push(Change::State(l.chat.turn.clone()));
        let changes = l.still_waits(shown, changes);
        l.publish(self, changes)?;
        Ok(true)
    }
}
