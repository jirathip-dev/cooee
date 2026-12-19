//! The agents half of the move: each persona and profile as an `agents/<id>/` folder, with its notes and skills.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;

use super::{Plan, Step, files_under, stem, tomls};
use crate::{
    agents::{self, Agent, Role, Style},
    memory::{self, Note},
    profiles::Profile,
};

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Persona {
    name: String,
    role: Option<Role>,
    style: Option<Style>,
    fleets: crate::config::Retired,
    avatar: Option<String>,
    character: String,
    instructions: String,
    folder: String,
    agent: String,
    model: String,
    effort: String,
    machine: crate::config::Retired,
    plugins: crate::config::Retired,
    can_message: Vec<String>,
    pinned: bool,
    profile: Option<String>,
}

impl Plan {
    fn profiles(&mut self) -> Vec<(PathBuf, Agent)> {
        let dir = self.config.join("profiles");
        let mut out: Vec<(PathBuf, Agent)> = Vec::new();
        for file in tomls(&dir) {
            let shown = self.show(&file);
            let read = fs::read_to_string(&file).map_err(|e| e.kind().to_string());
            let parsed = read.and_then(|t| {
                toml::from_str::<Profile>(&t).map_err(|_| "it doesn't parse".to_owned())
            });
            let p = match parsed.and_then(|p| p.check().map(|()| p)) {
                Ok(p) if p.hidden => {
                    self.warn(format!(
                        "{shown}: hidden, so not migrated; it stays in the backup"
                    ));
                    continue;
                }
                Ok(p) if out.iter().any(|(_, a)| a.id == p.name) => {
                    self.warn(format!(
                        "{shown}: a second profile {}; not migrated",
                        p.name
                    ));
                    continue;
                }
                Ok(p) => p.rooted(&dir),
                Err(e) => {
                    self.warn(format!(
                        "{shown}: not migrated ({e}); it stays in the backup"
                    ));
                    continue;
                }
            };
            let text = p
                .instructions
                .as_deref()
                .map(fs::read_to_string)
                .transpose();
            let text = text.unwrap_or_else(|_| {
                self.warn(format!("{shown}: its instructions file can't be read"));
                None
            });
            let id = p.name.clone();
            out.push((
                file,
                Agent {
                    id,
                    ..p.into_agent(text.unwrap_or_default())
                },
            ));
        }
        out
    }

    pub(super) fn agents(&mut self) {
        let profiles = self.profiles();
        let mut made: Vec<(Agent, Vec<PathBuf>)> = Vec::new();
        let mut used: Vec<String> = Vec::new();
        for file in tomls(&self.config.join("personas")) {
            let (id, shown) = (stem(&file).to_owned(), self.show(&file));
            let Some(p) = self.persona(&file, &id, &shown) else {
                continue;
            };
            let runs = p.profile.as_deref().map(|name| {
                let owner = profiles.iter().find(|(_, a)| a.id == name).cloned();
                (name.to_owned(), owner)
            });
            let mut a = from_persona(id, p);
            let mut from = vec![file];
            match runs {
                Some((name, Some((pf, f)))) => {
                    used.push(name);
                    self.merge(&mut a, f, &shown);
                    from.extend((!pf.as_os_str().is_empty()).then_some(pf));
                }
                Some((name, None)) => {
                    self.warn(format!(
                        "{shown}: runs as profile {name}, which is hidden or gone; it starts Plain"
                    ));
                }
                None => {}
            }
            made.push((a, from));
        }
        for (file, f) in profiles {
            if made.iter().any(|(a, _)| a.id == f.id) {
                if !used.contains(&f.id) {
                    let shown = self.show(&file);
                    self.warn(format!(
                        "{shown}: persona {} has its id but doesn't run as it; not migrated, it stays in the backup",
                        f.id
                    ));
                }
                continue;
            }
            let (role, style) = (Role::Plain, agents::style(None));
            made.push((Agent { role, style, ..f }, vec![file]));
        }
        let mut ids: Vec<String> = made.iter().map(|(a, _)| a.id.clone()).collect();
        for (a, from) in made {
            self.folder(a, &from);
        }
        self.agents = ids.len();
        for d in fs::read_dir(self.data.join("personas"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let id = d.file_name().to_string_lossy().into_owned();
            if d.path().is_dir() && agents::is_id(&id) && !ids.contains(&id) {
                self.kept(&id);
                ids.push(id);
            }
        }
    }

    fn persona(&mut self, file: &Path, id: &str, shown: &str) -> Option<Persona> {
        let read = fs::read_to_string(file).map_err(|e| e.kind().to_string());
        let parsed = read
            .and_then(|t| toml::from_str::<Persona>(&t).map_err(|_| "it doesn't parse".to_owned()));
        match parsed {
            Ok(p) if agents::is_id(id) => Some(p),
            Ok(_) => {
                self.warn(format!("{shown}: its name isn't an id; not migrated"));
                None
            }
            Err(e) => {
                self.warn(format!(
                    "{shown}: not migrated ({e}); its notes and skills move to agents/{id}/"
                ));
                None
            }
        }
    }

    fn merge(&mut self, a: &mut Agent, f: Agent, shown: &str) {
        let id = a.id.clone();
        if f.name != a.name {
            self.warn(format!(
                "agents/{id}: `name` differs in {shown} and its profile; the persona's is kept"
            ));
        }
        if !f.agent.is_empty() && !a.agent.is_empty() && f.agent != a.agent {
            self.warn(format!(
                "agents/{id}: `agent` differs in {shown} and its profile; the profile's is kept"
            ));
        }
        if a.instructions.trim().is_empty() {
            a.instructions.clone_from(&f.instructions);
        } else if !f.instructions.is_empty() {
            self.warn(format!(
                "agents/{id}: its profile's instructions were never read for it; not migrated"
            ));
        }
        if !f.agent.is_empty() {
            a.agent = f.agent;
        }
        if !f.folder.is_empty() {
            a.folder = f.folder;
        }
        a.avatar = a.avatar.take().or(f.avatar);
        (a.account, a.settings, a.env, a.mcp, a.policy) =
            (f.account, f.settings, f.env, f.mcp, f.policy);
        (a.fallback, a.purpose, a.mode) = (f.fallback, f.purpose, f.mode);
    }

    fn folder(&mut self, mut a: Agent, from: &[PathBuf]) {
        let dir = self.config.join("agents").join(&a.id);
        let profiles = self.config.join("profiles");
        if let Some(s) = a.settings.clone()
            && let Ok(rel) = s.strip_prefix(&profiles)
        {
            if !s.exists() {
                let shown = self.show(&s);
                self.warn(format!(
                    "agents/{}: its settings {shown} don't exist; it names agents/{}/{} instead",
                    a.id,
                    a.id,
                    rel.display()
                ));
            }
            let files = if s.is_dir() {
                files_under(&s)
            } else if s.exists() {
                vec![s.clone()]
            } else {
                Vec::new()
            };
            for from in files {
                let to = dir.join(from.strip_prefix(&profiles).unwrap_or(&from));
                if fs::read(&from).is_ok_and(|b| {
                    String::from_utf8_lossy(&b).contains(&*profiles.to_string_lossy())
                }) {
                    let shown = self.show(&to);
                    self.warn(format!(
                        "{shown}: names a path under profiles/, which is renamed as its backup"
                    ));
                }
                self.steps.push(Step::Copy { to, from });
            }
            a.settings = Some(rel.to_owned());
        }
        for (name, bytes) in agents::files(&a) {
            self.write(dir.join(name), from, bytes, String::new());
        }
        self.kept(&a.id);
    }

    pub(super) fn kept(&mut self, id: &str) {
        let (old, dir) = (
            self.data.join("personas").join(id),
            self.config.join("agents").join(id),
        );
        let jsonl = old.join("memory.jsonl");
        if let Ok(text) = fs::read_to_string(&jsonl) {
            let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
            let notes: Vec<Note> = lines
                .iter()
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect();
            let bad = lines.len() - notes.len();
            if bad > 0 {
                let shown = self.show(&jsonl);
                self.warn(format!(
                    "{shown}: {bad} lines don't parse; they stay in the backup"
                ));
            }
            let (notes, md) = memory::render(notes);
            let note = format!(" ({} notes)", notes.len());
            self.write(dir.join("memory.md"), &[jsonl], md.into_bytes(), note);
        }
        let skills = old.join("skills");
        for from in files_under(&skills) {
            let to = dir
                .join("skills")
                .join(from.strip_prefix(&skills).unwrap_or(&from));
            self.steps.push(Step::Copy { to, from });
        }
    }
}

fn from_persona(id: String, p: Persona) -> Agent {
    let role = p.role.unwrap_or(Role::Plain);
    Agent {
        id,
        name: p.name,
        role,
        style: agents::style(p.style),
        avatar: p.avatar,
        character: p.character,
        instructions: p.instructions,
        folder: p.folder,
        agent: p.agent,
        model: p.model,
        effort: p.effort,
        pinned: p.pinned,
        ..Agent::default()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::agents::Agent;

    #[test]
    fn a_profile_without_an_agent_keeps_the_personas() {
        let mut plan = super::super::plan(Path::new("/nowhere"), Path::new("/nowhere"), "d");
        let mut a = Agent {
            id: "kai".into(),
            agent: "claude-acp".into(),
            ..Agent::default()
        };
        let f = Agent {
            account: Some("work".into()),
            ..Agent::default()
        };
        plan.merge(&mut a, f, "personas/kai.toml");
        assert_eq!(a.agent, "claude-acp");
        assert_eq!(a.account.as_deref(), Some("work"));
        assert!(!plan.lines().iter().any(|l| l.contains("`agent` differs")));
    }
}
