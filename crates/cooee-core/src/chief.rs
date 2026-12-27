use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::Serialize;

use crate::{
    Config,
    agents::{self, Agent, Home, Role},
    disk, mcp, skills,
};

pub use crate::agents::CHIEF as ID;

const CHARACTER: &str = include_str!("chief/CHARACTER.md");
const INSTRUCTIONS: &str = include_str!("chief/INSTRUCTIONS.md");

mod access;

pub use access::Access;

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

/// Makes Chief's folder with `agent`: pinned to Home, drawing `show` cards, its heartbeat on (#1045); an existing Chief is returned as it is, and anything else at its folder is refused, never changed.
pub fn create(config: &Path, data: &Path, agent: &str) -> io::Result<Agent> {
    let there = || find(Some(config), data);
    if let Some(a) = there() {
        return Ok(a);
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
    let files = agents::files(&a);
    let _held = match agents::make(config, ID, &files.each_ref().map(|(f, t)| (*f, t.as_str()))) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            return there().ok_or_else(|| {
                refused(format!(
                    "{} is there already and isn't Chief: rename it, then run cooee setup again",
                    config.join("agents").join(ID).display()
                ))
            });
        }
        made => made?,
    };
    there().ok_or_else(|| io::Error::other("Chief's folder was not read back"))
}

fn archive_dir(config: &Path) -> PathBuf {
    config.join("agents").join(agents::ARCHIVE)
}

/// Moves persona `id`'s folder to `agents/.archive/<id>`, where no list reads it; its chats stay.
pub fn archive(config: &Path, id: &str) -> io::Result<()> {
    if id == ID {
        return Err(refused("IS_CHIEF: Chief is never archived"));
    }
    let gone = |_| refused(format!("NO_PERSONA: {id}"));
    let from = agents::home(config, id).map_err(gone)?;
    let _held = from.hold().map_err(gone)?;
    let to = archive_dir(config).join(id);
    if to.exists() {
        return Err(refused(format!("an archived {id} is there already")));
    }
    fs::create_dir_all(archive_dir(config))?;
    fs::rename(from.path(), to)
}

/// Brings archived persona `id` back.
pub fn restore(config: &Path, id: &str) -> io::Result<()> {
    let none = || refused(format!("NO_PERSONA: no archived {id}"));
    let from = archive_dir(config).join(id);
    if !agents::is_id(id) || !from.join("agent.toml").is_file() {
        return Err(none());
    }
    let _held = agents::hold(config, id)?;
    if !from.join("agent.toml").is_file() {
        return Err(none());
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

pub(crate) const CHIEF_KEYS: &str = "port auto_update update_channel perf logs history fresh";

/// A change that waits on the owner's card.
#[derive(Debug, Clone)]
pub enum Change {
    McpRemove(String),
    McpSwitch(String, bool),
    SecretSet(String),
    SecretRemove(String),
    File {
        path: PathBuf,
        home: Option<Home>,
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

fn stale() -> io::Error {
    refused("changed on disk meanwhile: nothing was written, ask again")
}

/// Saves `a`, the edit a card showed, to the bot the card was made for (`home`): refused when that bot is no longer at `a.version`, or no longer the one there.
pub fn save_carded(config: &Path, data: &Path, home: &Home, a: Agent) -> io::Result<Agent> {
    agents::save_in(config, data, home, a).map_err(|e| match e.get_ref() {
        Some(s) if s.is::<disk::Stale>() => stale(),
        _ if e.kind() == io::ErrorKind::NotFound => stale(),
        _ => e,
    })
}

/// Writes `text` over the file at `path`, holding what its other savers do: the bot whose file it is (`home`), else the file itself; refused when it is no longer at `version`, or the bot is no longer the one the card was made for.
pub fn write_carded(path: &Path, home: Option<&Home>, version: &str, text: &str) -> io::Result<()> {
    let gone = |e: io::Error| match e.kind() {
        io::ErrorKind::NotFound => stale(),
        _ => e,
    };
    let _held = home
        .map_or_else(|| cooee_base::locked_inside(path), Home::hold)
        .map_err(gone)?;
    if disk::version(&[path]) != version {
        return Err(stale());
    }
    cooee_base::write_inside(path, text.as_bytes()).map_err(gone)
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
        (path, home): (&Path, Option<Home>),
        title: String,
        f: impl FnOnce(&str) -> Result<String, String>,
    ) -> Result<Self, String> {
        let ([read], version) = disk::read(&[path]);
        let old = read.and_then(|b| String::from_utf8(b).map_err(io::Error::other));
        let old = old.map_err(|e| format!("{}: {e}", path.display()))?;
        let new = f(&old)?;
        if new == old {
            return Err("nothing to change".to_owned());
        }
        Ok(Self {
            detail: skills::diff(&old, &new),
            change: Change::File {
                path: path.to_owned(),
                home,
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
        Self::file((path, None), title, |t| {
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
