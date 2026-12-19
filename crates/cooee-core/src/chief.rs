use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::Serialize;

use crate::{
    Config,
    agents::{self, Agent, Role},
    disk, mcp, skills,
};

/// Chief's folder name and id.
pub const ID: &str = "chief";

const CHARACTER: &str = include_str!("chief/CHARACTER.md");
const INSTRUCTIONS: &str = include_str!("chief/INSTRUCTIONS.md");

fn refused(why: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why.into())
}

/// Chief, when there is one: the persona in folder `chief` whose role is chief.
#[must_use]
pub fn find(config: Option<&Path>, data: &Path) -> Option<Agent> {
    agents::find(config, data, ID)
        .ok()
        .filter(|a| a.role == Role::Chief)
}

/// Makes Chief's folder with `agent`: pinned to Home, drawing `show` cards, its heartbeat on (#1045); an existing Chief is returned as it is.
pub fn create(config: &Path, data: &Path, agent: &str) -> io::Result<Agent> {
    if let Some(a) = find(Some(config), data) {
        return Ok(a);
    }
    let d = config.join("agents").join(ID);
    // A folder with no `agent.toml` is a create that stopped partway: it is finished, not refused.
    if d.join("agent.toml").exists() {
        return Err(refused(format!(
            "{} is a persona of yours: rename its folder, then run cooee setup again",
            d.display()
        )));
    }
    let a = Agent {
        name: "Chief".to_owned(),
        role: Role::Chief,
        agent: agent.to_owned(),
        pinned: true,
        character: CHARACTER.to_owned(),
        instructions: INSTRUCTIONS.to_owned(),
        cards: Some("show".to_owned()),
        heartbeat: Some(agents::Heartbeat {
            on: true,
            ..agents::Heartbeat::default()
        }),
        ..Agent::default()
    };
    // `agent.toml` last: until it is there, `find` sees no Chief and a retry writes every file again.
    for (file, bytes) in agents::files(&a).into_iter().rev() {
        crate::write_private(&d.join(file), &bytes)?;
    }
    find(Some(config), data).ok_or_else(|| io::Error::other("Chief's folder was not read back"))
}

fn archive_dir(config: &Path) -> PathBuf {
    config.join("agents").join(".archive")
}

/// Moves persona `id`'s folder to `agents/.archive/<id>`, where no list reads it; its chats stay.
pub fn archive(config: &Path, id: &str) -> io::Result<()> {
    if id == ID {
        return Err(refused("IS_CHIEF: Chief is never archived"));
    }
    let from = agents::home(config, id).map_err(|_| refused(format!("NO_PERSONA: {id}")))?;
    let to = archive_dir(config).join(id);
    if to.exists() {
        return Err(refused(format!("an archived {id} is there already")));
    }
    fs::create_dir_all(archive_dir(config))?;
    fs::rename(from.path(), to)
}

/// Brings archived persona `id` back.
pub fn restore(config: &Path, id: &str) -> io::Result<()> {
    let from = archive_dir(config).join(id);
    if !agents::is_id(id) || !from.join("agent.toml").is_file() {
        return Err(refused(format!("NO_PERSONA: no archived {id}")));
    }
    let to = config.join("agents").join(id);
    if to.exists() {
        return Err(refused(format!("{id} is taken by another persona now")));
    }
    fs::rename(from, to)
}

/// The archived personas' ids.
#[must_use]
pub fn archived(config: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(archive_dir(config))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|n| agents::is_id(n))
        .collect();
    out.sort();
    out
}

/// The keys Chief sets on a persona with no card: none starts a program or names a secret.
pub const PERSONA_KEYS: &str =
    "name character instructions avatar agent model effort who_can_message purpose mode";

/// The only config keys Chief may propose: none starts a program, names a secret, a path or what cooee trusts, opens the server to other hosts, or changes how long an approval waits.
pub const CHIEF_KEYS: &str = "port auto_update update_channel perf logs history fresh";

/// A change that waits on the owner's card; #3 adds the MCP registry's and persona access constructors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    McpRemove(String),
    McpSwitch(String, bool),
    SecretSet(String),
    SecretRemove(String),
    File {
        path: PathBuf,
        version: String,
        text: String,
    },
}

/// A change with the card that shows it: its title and detail are made from the value that is applied, and only its constructors make one.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Carded {
    /// What is applied.
    pub change: Change,
    /// The card's title.
    pub title: String,
    /// The card's exact change.
    pub detail: String,
}

fn text<T: Serialize>(v: &T) -> Result<String, String> {
    serde_json::to_value(v)
        .map(|v| crate::toml_text(&v))
        .map_err(|e| e.to_string())
}

impl Carded {
    /// Saves secret `name`; the owner types its value into the card.
    pub fn secret_set(name: &str, why: &str) -> Result<Self, String> {
        if !mcp::var(name) {
            return Err("BAD_NAME: name the secret like a variable: FLIGHTS_KEY".to_owned());
        }
        let why: String = why.trim().chars().take(300).collect();
        Ok(Self {
            change: Change::SecretSet(name.to_owned()),
            title: format!("save secret {name} in the keychain: {why}"),
            detail: name.to_owned(),
        })
    }

    /// Removes secret `name`, one of `names`.
    pub fn secret_remove(names: &[String], name: &str) -> Result<Self, String> {
        if !names.iter().any(|n| n == name) {
            return Err(format!("NO_SECRET: no secret {name}"));
        }
        Ok(Self {
            change: Change::SecretRemove(name.to_owned()),
            title: format!("remove secret {name}"),
            detail: name.to_owned(),
        })
    }

    fn file(
        path: &Path,
        title: String,
        f: impl FnOnce(&str) -> Result<String, String>,
    ) -> Result<Self, String> {
        let old = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let version = disk::version(&[path]);
        let new = f(&old)?;
        if new == old {
            return Err("nothing to change".to_owned());
        }
        Ok(Self {
            detail: skills::diff(&old, &new),
            change: Change::File {
                path: path.to_owned(),
                version,
                text: new,
            },
            title,
        })
    }

    /// Sets the keys of `set` and removes those of `unset` in config file `path`; it applies at cooee's next start.
    pub fn config(
        path: &Path,
        set: &serde_json::Map<String, serde_json::Value>,
        unset: &[String],
    ) -> Result<Self, String> {
        let set: toml::Table =
            serde_json::from_value(set.clone().into()).map_err(|e| format!("BAD_CONFIG: {e}"))?;
        let keys: Vec<&str> = set
            .keys()
            .map(String::as_str)
            .chain(unset.iter().map(String::as_str))
            .collect();
        if let Some(k) = keys
            .iter()
            .find(|k| !CHIEF_KEYS.split(' ').any(|o| o == **k))
        {
            return Err(format!(
                "BAD_KEY: only the owner edits {k}; Chief proposes only {CHIEF_KEYS}"
            ));
        }
        let title = format!(
            "change config.toml: {} (applies at cooee's next start)",
            keys.join(", ")
        );
        Self::file(path, title, |t| {
            let all: toml::Table = toml::from_str(t).map_err(|e| format!("BAD_CONFIG: {e}"))?;
            let was: toml::Table = all
                .into_iter()
                .filter(|(k, _)| keys.contains(&k.as_str()))
                .collect();
            let mut now = was.clone();
            now.extend(set.clone());
            now.retain(|k, _| !unset.iter().any(|u| u == k));
            let new = disk::patch(t, &text(&was)?, &text(&now)?).map_err(|e| e.to_string())?;
            toml::from_str::<Config>(&new).map_err(|e| format!("BAD_CONFIG: {}", e.message()))?;
            Ok(new)
        })
    }
}

#[cfg(test)]
mod tests;
