use std::{io, path::Path};

pub use cooee_core::api::SkillProposal;
use cooee_core::{
    Item, Queued,
    agents::{self, Home},
    skills::{self, Library, Name, Skill, Update},
};

use super::proposals::Proposed;
use super::{Hub, HubError, live::Live};

impl Hub {
    /// An agent's `skill` proposal in thread `id` (#218): a card with the skill's file, or an edit's diff; nothing is saved until the owner approves it.
    pub fn propose_skill(
        &self,
        (id, token): (&str, &str),
        p: &SkillProposal,
    ) -> Result<Item, HubError> {
        let home = self.home_of(id, token)?;
        let persona = self.token_of(id, token)?.profile;
        let name: Name = p
            .name
            .parse()
            .map_err(|e: skills::Error| HubError::Refused(e.to_string()))?;
        let skill = Skill::new(name, &p.description, &p.body)
            .map_err(|e| HubError::Refused(e.to_string()))?;
        let replaces: Option<Name> = p
            .replaces
            .as_deref()
            .map(str::parse)
            .transpose()
            .map_err(|e: skills::Error| HubError::Refused(e.to_string()))?;
        let old = skills::folder(&home)
            .check(&skill, replaces.as_ref())
            .map_err(|e| HubError::Refused(e.to_string()))?;
        let verb = if replaces.is_some() { "edit" } else { "add" };
        let tool = format!(
            "{verb} {persona}'s skill {}: {}",
            skill.name(),
            skill.description()
        );
        let detail = skills::diff(&old, &skill.file());
        let pending = Proposed::Skill {
            persona,
            skill,
            replaces,
        };
        self.raise(id, (tool, "skill", detail), pending)
    }

    /// Brings thread `id`'s persona's library skills up to `library` (#496), fetching in `work`: an unedited one is replaced, an edited one kept and its update raised as a `skill` diff card in the thread. Says what it did.
    pub fn update_skills(
        &self,
        id: &str,
        library: &Library,
        work: &Path,
    ) -> Result<Vec<String>, HubError> {
        let thread = self.list().into_iter().find(|t| t.id == id);
        let persona = thread
            .ok_or_else(|| HubError::NoThread(id.to_owned()))?
            .persona;
        let home = self
            .config_dir()
            .ok_or_else(|| io::Error::other("no config folder"))
            .and_then(|c| agents::home(c, &persona))
            .map_err(|_| HubError::Refused(format!("thread {id} has no persona")))?;
        let done = library
            .update(&skills::folder(&home), &skills::fetch(work))
            .map_err(|e| HubError::Refused(e.to_string()))?;
        let mut said = Vec::new();
        for (name, u) in done {
            said.push(match u {
                Update::Current => format!("{name}: up to date"),
                Update::Updated => format!("{name}: updated"),
                Update::Kept { new, old } => {
                    let tool = format!(
                        "update {persona}'s skill {name}: you edited it, so it stays until you approve"
                    );
                    let detail = skills::diff(&old, &new.file());
                    let pending = Proposed::Skill {
                        persona: persona.clone(),
                        skill: new,
                        replaces: Some(name.clone()),
                    };
                    self.raise(id, (tool, "skill", detail), pending)?;
                    format!("{name}: you edited it, so it is kept; the card shows the update")
                }
            });
        }
        Ok(said)
    }

    /// An agent's `skill` read in thread `id` (#218): its persona's skill `name`'s body, at most 8,000 characters.
    pub fn read_skill(&self, (id, token): (&str, &str), name: &str) -> Result<String, HubError> {
        let home = self.home_of(id, token)?;
        let name: Name = name
            .parse()
            .map_err(|e: skills::Error| HubError::Refused(e.to_string()))?;
        let s = skills::folder(&home).read(&name).map_err(|e| match e {
            skills::Error::NoSkill { name, .. } => {
                let persona = home
                    .path()
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                HubError::Refused(format!("no skill {name} for {persona}"))
            }
            other => HubError::Refused(other.to_string()),
        })?;
        Ok(s.body().chars().take(8000).collect())
    }

    pub(super) fn skill_news(&self, l: &Live, q: &Queued) -> Option<(String, String)> {
        let first = q.text.split_whitespace().next().unwrap_or_default();
        let command = first.strip_prefix('/').is_some_and(|c| !c.contains('/'));
        if command || l.meta.profile.is_empty() {
            return None;
        }
        let bot = agents::find(self.config_dir(), &self.data, &l.meta.profile).ok()?;
        let known = skills::known(&bot, self.config_dir());
        let news = known.news(&l.meta.skills)?;
        Some((known.mark, news))
    }

    pub(super) fn home_of(&self, id: &str, token: &str) -> Result<Home, HubError> {
        let meta = self.token_of(id, token)?;
        let config = self
            .config_dir()
            .ok_or_else(|| HubError::Refused("no config folder".to_owned()))?;
        agents::home(config, &meta.profile)
            .map_err(|_| HubError::Refused(format!("thread {id} has no persona")))
    }
}
