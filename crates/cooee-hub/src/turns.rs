//! A thread's turns apart from HTTP (legacy `turns.rs`): starting one ([`start`]), and sending, restarting,
//! retrying, forgetting and answering in one ([`Again`]); each blocks, so a route runs it off the async runtime.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use cooee_core::{
    Answer, Item, Via,
    agents::Agent,
    api::{File, Start},
    logins::Logins,
    shed_proto::ErrorCode,
};

use crate::{
    Hub, HubError, Upload,
    recipe::{Data, profiles, recipe, seated},
};

/// What a turn runs on: the hub, the providers' sign-ins and the data and config folders.
#[derive(Clone)]
pub struct Turns {
    /// The threads.
    pub hub: Arc<Hub>,
    /// The providers' sign-ins.
    pub logins: Arc<Logins>,
    /// The data folder and the config folder.
    pub data: Arc<Data>,
}

/// `files` decoded.
pub fn uploads(files: &[File]) -> Result<Vec<Upload>, HubError> {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD;
    let decode = |f: &File| b64.decode(&f.data).map(|data| (f.name.clone(), data));
    files
        .iter()
        .map(|f| decode(f).map(|(name, data)| Upload { name, data }))
        .collect::<Result<_, _>>()
        .map_err(|e| HubError::Refused(format!("a file isn't base64: {e}")))
}

/// Starts thread `new` (a persona's open one chat takes it as a message instead): its id.
pub fn start(s: &Turns, new: Start) -> Result<String, HubError> {
    let files = uploads(&new.files)?;
    let (data, config) = (&s.data.0, s.data.1.as_deref());
    let profile = new.profile.clone().unwrap_or_default();
    let main = persona_of((data, config), &profile, new.setup);
    if let Some(open) = main.as_ref().and_then(|a| open_chat(&s.hub, a)) {
        let a = Again::of(s, open.clone());
        a.send((&new.text, &new.random_id.0), &files, None)?;
        return Ok(open);
    }
    let list = profiles((data, config));
    let picked = (new.model, new.effort);
    let asked = new.folder.clone();
    let (agent, folder, recipe) = recipe(
        &s.logins,
        (data, config, &list, &s.hub.mcp()?),
        (&new.agent, new.account.as_deref(), &profile),
        new.folder,
        (picked, new.setup),
    )?;
    let folder = main
        .as_ref()
        .map_or_else(|| topic_folder(asked, folder), Agent::main_folder);
    let id = if new.background || !files.is_empty() {
        let name = s.logins.provider_name(&agent);
        s.hub.create_later(
            (&agent, &name),
            &folder,
            (&new.text, &new.random_id.0, &files),
            recipe,
        )?
    } else {
        s.hub
            .create(&agent, &folder, &new.text, &new.random_id.0, &recipe)?
    };
    if let (Some(a), Some(config)) = (main, config) {
        keep_main(&s.hub, (config, data), &a, &id);
    }
    Ok(id)
}

fn persona_of((data, config): (&Path, Option<&Path>), profile: &str, setup: bool) -> Option<Agent> {
    let config = config.filter(|c| !setup && cooee_core::agents::home(c, profile).is_ok())?;
    profiles((data, Some(config)))
        .into_iter()
        .find(|a| a.id == profile)
}

fn open_chat(hub: &Hub, a: &Agent) -> Option<String> {
    let (t, _) = hub.thread(&a.main).ok()?;
    (!t.closed && !t.archived && t.past.is_empty()).then_some(t.id)
}

fn keep_main(hub: &Hub, (config, data): (&Path, &Path), a: &Agent, id: &str) {
    if open_chat(hub, a).is_some() {
        return;
    }
    if let Err(e) = cooee_core::agents::main_chat::set_main(config, data, &a.id, id) {
        cooee_core::note!("cooee: {}'s main chat: {e}", a.id);
    }
}

fn topic_folder(asked: PathBuf, default: PathBuf) -> PathBuf {
    if asked.as_os_str() == "scratch" {
        PathBuf::new()
    } else if asked.as_os_str().is_empty() {
        default
    } else {
        asked
    }
}

fn gone(e: &HubError) -> bool {
    matches!(e, HubError::Shed(e) if e.code() == Some(ErrorCode::NoSuchTerminal))
}

/// A turn again in thread `id`: a message, a restart, a retry, a fresh start or an answer to a card.
pub struct Again {
    /// The thread.
    pub id: String,
    /// The threads.
    pub hub: Arc<Hub>,
    logins: Arc<Logins>,
    data: Arc<Data>,
}

impl Again {
    /// Thread `id`'s turns on `s`.
    #[must_use]
    pub fn of(s: &Turns, id: String) -> Self {
        Self {
            id,
            hub: Arc::clone(&s.hub),
            logins: Arc::clone(&s.logins),
            data: Arc::clone(&s.data),
        }
    }

    fn recipe(&self) -> Result<(crate::Recipe, String), HubError> {
        let (t, _) = self.hub.thread(&self.id)?;
        let (data, config) = (&self.data.0, self.data.1.as_deref());
        let list = profiles((data, config));
        let (_, _, recipe) = recipe(
            &self.logins,
            (data, config, &list, &self.hub.mcp()?),
            (&t.agent, Some(&t.account), &t.profile),
            PathBuf::new(),
            ((t.model, t.effort), t.setup),
        )?;
        Ok((recipe, self.logins.provider_name(&t.agent)))
    }

    /// Starts the thread's agent again with its recipe now.
    pub fn restart(&self) -> Result<(), HubError> {
        self.hub.restart(&self.id, &self.recipe()?.0)
    }

    /// Retries the turn that failed.
    pub fn retry(&self) -> Result<(), HubError> {
        let (recipe, name) = self.recipe()?;
        self.hub.retry(&self.id, recipe, &name)
    }

    fn again<T>(&self, f: impl Fn() -> Result<T, HubError>) -> Result<T, HubError> {
        match f() {
            Err(e) if gone(&e) => self.restart().and_then(|()| f()),
            done => done,
        }
    }

    fn refresh(&self) -> Result<(), HubError> {
        let recipe = self.recipe()?.0;
        let summary = match self.hub.summarize(&self.id) {
            Ok(s) => Some(s),
            Err(e) if gone(&e) => {
                if self.hub.resume(&self.id, &recipe)? {
                    Some(self.hub.summarize(&self.id)?)
                } else {
                    None
                }
            }
            Err(e) => return Err(e),
        };
        self.hub.renew(&self.id, &recipe, summary.as_deref())
    }

    /// Sends `text` keyed `random_id` with `files` (a fresh start first when one is due); a gone agent restarts once.
    pub fn send(
        &self,
        (text, random_id): (&str, &str),
        files: &[Upload],
        via: Option<Via>,
    ) -> Result<Item, HubError> {
        if self.hub.fresh_due(&self.id)
            && let Err(e) = self.refresh()
        {
            cooee_core::note!("cooee: {}: fresh start: {e}", self.id);
        }
        self.again(|| self.hub.send(&self.id, text, random_id, files, via))
    }

    /// Starts the thread fresh, with no summary.
    pub fn forget(&self) -> Result<(), HubError> {
        self.hub.renew(&self.id, &self.recipe()?.0, None)
    }

    /// The owner's answer `a` by `by` to card `item`; a gone agent restarts once.
    pub fn act(&self, item: u64, a: &Answer, by: &str) -> Result<(), HubError> {
        self.again(|| self.hub.act(&self.id, item, a, by))
    }

    /// Option `option` (with `value`) of approval `item`, by device `by`: a fallback card's seat relaunches on it.
    /// Check [`Hub::proof`] first: an option that needs Face ID must carry a verified passkey assertion.
    pub fn approve(
        &self,
        (item, option, value): (u64, &str, Option<&str>),
        by: &str,
    ) -> Result<Option<Item>, HubError> {
        let (id, hub) = (&self.id, &self.hub);
        if let Some(seat) = hub.fallback_seat(id, item, option) {
            let dirs = (self.data.0.as_path(), self.data.1.as_deref());
            let recipe = seated(hub, &self.logins, dirs, id, &seat)?;
            return hub.fall_back((id, item), option, &recipe, by);
        }
        hub.approve(id, item, option, value, by)
    }
}
