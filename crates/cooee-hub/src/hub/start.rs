use std::{
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, PoisonError},
    time::Duration,
};

use cooee_core::{Agent, Calls as _, Launch, Queued, provider::Gap, routines::Mark};

use super::{Hub, HubError, Upload, lock, now};
use first::Begin;

mod first;
mod launch;

pub(super) const AGENTS_FOR: u64 = 60_000;
const AGENTS_WAIT: Duration = Duration::from_secs(2);
pub(super) const READY: f64 = 60.0;
type Listed = Result<Vec<Agent>, String>;
/// How a thread starts besides its agent, folder and first message.
#[derive(Debug, Clone, Default)]
pub struct Recipe {
    /// The account's label, as the header shows it.
    pub account: String,
    /// The profile's id.
    pub profile: String,
    /// The account's folder, the profile's settings, env and policy.
    pub launch: Launch,
    /// The approval policy it starts under, if not the profile's.
    pub policy: Option<String>,
    /// Sent ahead of the first message, which is stored alone.
    pub instructions: String,
    /// The model picked (#553 row 34; empty: the agent's default), its words in `launch`.
    pub model: String,
    /// The effort picked, as `model`.
    pub effort: String,
    /// The MCP servers its profile picks (#56), each run through cooee's proxy.
    pub mcp: Vec<String>,
    /// The room it is a member's session of (#154; its persona is `profile`).
    pub room: String,
    /// The thread whose persona asked this one's (#156).
    pub asked_by: String,
    /// Chief's chat that handed the owner to this one (#802).
    pub handed_by: String,
    /// A setup chat (#270).
    pub setup: bool,
    /// The routine whose run starts it (#75).
    pub routine: Option<Mark>,
    /// The mark of the skills its instructions name.
    pub skills: String,
    /// What its persona's harness can't be told on this account (#503).
    pub gaps: Vec<Gap>,
    /// Its folder on the bots' computer, where it works while the owner has that on and its agent can run there; none: it works on this Mac.
    pub away: Option<PathBuf>,
}

const TITLE: usize = 28;

#[derive(Default)]
pub(super) struct State {
    agents: Mutex<(Option<Listed>, u64)>,
    listed: Condvar,
}

impl Hub {
    /// The installed ACP agents, as last checked; right after start, waits briefly for the first check.
    pub fn agents(&self) -> Result<Vec<Agent>, String> {
        let agents = lock(&self.areas.start.agents);
        let (agents, _) = self
            .areas
            .start
            .listed
            .wait_timeout_while(agents, AGENTS_WAIT, |a| a.0.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        agents
            .0
            .clone()
            .unwrap_or_else(|| Err("the agent list is still loading".to_owned()))
    }

    pub(super) fn refresh(&self, at: u64, now: bool) {
        if !now && at.saturating_sub(lock(&self.areas.start.agents).1) < AGENTS_FOR {
            return;
        }
        let fresh = self.shed.installed().map_err(|e| e.to_string());
        let mut agents = lock(&self.areas.start.agents);
        agents.1 = at;
        match fresh {
            Err(e) if matches!(agents.0, Some(Ok(_))) => {
                cooee_core::note!("cooee: kept the agent list: {e}");
            }
            fresh => agents.0 = Some(fresh),
        }
        self.areas.start.listed.notify_all();
    }

    pub(super) fn adapter(&self, id: &str) -> Vec<String> {
        let find = || {
            let agents = self.agents().ok()?;
            agents.into_iter().find(|a| a.id == id).map(|a| a.cmd)
        };
        find()
            .or_else(|| {
                self.refresh(now(), true);
                find()
            })
            .unwrap_or_default()
    }

    /// Starts a thread: ACP agent `agent` in `folder` (inside a root; empty: its own scratch folder) as a new shed terminal, as `recipe` says, then sends `text`.
    pub fn create(
        &self,
        agent: &str,
        folder: &Path,
        text: &str,
        random_id: &str,
        recipe: &Recipe,
    ) -> Result<String, HubError> {
        let folder = self.place(folder)?;
        self.start(agent, &folder, text, random_id, recipe)
    }

    /// [`Hub::create`] in a folder of cooee's own, not checked against the roots.
    pub fn start(
        &self,
        agent: &str,
        folder: &Path,
        text: &str,
        random_id: &str,
        recipe: &Recipe,
    ) -> Result<String, HubError> {
        self.start_in(agent, folder, (text, random_id, &[]), recipe)
    }

    pub(super) fn start_in(
        &self,
        agent: &str,
        folder: &Path,
        (text, random_id, files): (&str, &str, &[Upload]),
        recipe: &Recipe,
    ) -> Result<String, HubError> {
        self.shed.hello()?;
        let (id, fresh) = self.admit(agent, folder, text, random_id, recipe)?;
        self.pending_seat(&recipe.room, &recipe.profile, &id);
        if self.holds_first(&id, random_id) {
            return Ok(id);
        }
        let files = if files.is_empty() {
            Vec::new()
        } else {
            self.keep(&id, files)?
        };
        let first = Queued {
            text: text.to_owned(),
            random_id: random_id.to_owned(),
            files,
            ..Queued::default()
        };
        let done = self.connect(&id, (fresh, false), first, recipe);
        if recipe.room.is_empty() {
            return done.map(|()| id);
        }
        match self.accepted(&id, random_id, done) {
            Ok(()) => Ok(id),
            Err(e) => {
                self.leave(&id);
                Err(e)
            }
        }
    }

    pub(crate) fn create_later(
        self: &Arc<Self>,
        (agent, name): (&str, &str),
        folder: &Path,
        (text, random_id, files): (&str, &str, &[Upload]),
        recipe: Recipe,
    ) -> Result<String, HubError> {
        let folder = self.place(folder)?;
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        let titled = if text.trim().is_empty() {
            names.join(", ")
        } else {
            text.to_owned()
        };
        let (id, _) = self.admit(agent, &folder, &titled, random_id, &recipe)?;
        self.hold_first(&id, (text, random_id, files), recipe.policy.clone())?;
        self.open_first(&id, recipe, name, Begin::New)?;
        Ok(id)
    }

    /// Starts thread `id`'s agent again after its start failed (none failed, or one runs: nothing), and sends its first message; as [`Hub::create_later`].
    pub fn retry(self: &Arc<Self>, id: &str, recipe: Recipe, name: &str) -> Result<(), HubError> {
        self.open_first(id, recipe, name, Begin::Retry)
    }
}

pub(super) fn opening(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default().trim();
    let cut: String = line.chars().take(TITLE + 1).collect();
    if cut.chars().count() <= TITLE {
        return cut;
    }
    let words = cut.rsplit_once(char::is_whitespace).map(|w| w.0);
    let words = words.map_or_else(|| cut.chars().take(TITLE).collect(), str::to_owned);
    words.trim_end().to_owned()
}

#[cfg(test)]
mod tests;
