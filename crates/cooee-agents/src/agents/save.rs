use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{
    Agent, FILES, Home, Role, check, dir, find, hold, home, kept::kept, parsed, refused, slug,
    style, taken, whole,
};
use crate::{disk, mcp};

fn card(a: &Agent) -> String {
    let card = Agent {
        id: String::new(),
        character: String::new(),
        instructions: String::new(),
        version: String::new(),
        unknown: Vec::new(),
        ..a.clone()
    };
    crate::toml_text(&serde_json::to_value(card).unwrap_or_default())
}

#[must_use]
pub fn files(a: &Agent) -> [(&'static str, String); 3] {
    [
        ("agent.toml", card(a)),
        ("INSTRUCTIONS.md", a.instructions.clone()),
        ("CHARACTER.md", a.character.clone()),
    ]
}

fn fresh_id(config: &Path, name: &str) -> io::Result<String> {
    let mut id = slug(name);
    if id.is_empty() && !name.trim().is_empty() {
        id = format!("bot-{}", crate::hex(&crate::random(4)?));
    }
    if id.is_empty() || taken(config, &id) {
        return Err(unnamed(name));
    }
    Ok(id)
}

fn unnamed(name: &str) -> io::Error {
    refused(format!("{name:?} needs a name of its own"))
}

/// Makes agent `id`'s folder of `files` (names and texts), `agent.toml` last, held until the returned lock is dropped; `AlreadyExists` when there is a folder, and no folder left by a failed one.
pub fn make(config: &Path, id: &str, files: &[(&str, &str)]) -> io::Result<fs::File> {
    let held = hold(config, id)?;
    let d = dir(config, id);
    fs::create_dir(&d)?;
    let (card, rest): (Vec<_>, Vec<_>) = files.iter().partition(|(f, _)| *f == "agent.toml");
    let written = (rest.into_iter().chain(card))
        .try_for_each(|(f, text)| crate::write_private(&d.join(f), text.as_bytes()));
    if written.is_err() {
        fs::remove_dir_all(&d).ok();
    }
    written.map(|()| held)
}

fn text(file: &Path, read: io::Result<Vec<u8>>) -> io::Result<Option<String>> {
    let read = match read {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        read => read.and_then(|b| {
            String::from_utf8(b).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
        }),
    };
    read.map(Some)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", file.display())))
}

fn texts(files: &[PathBuf; 3], version: &str) -> io::Result<[Option<String>; 3]> {
    let ([card, instructions, character], now) = disk::read(files);
    let [toml, second, third] = files;
    let texts = [
        text(toml, card)?,
        text(second, instructions)?,
        text(third, character)?,
    ];
    if !version.is_empty() && version != now {
        return Err(io::Error::other(disk::Stale(toml.display().to_string())));
    }
    Ok(texts)
}

/// Saves `a`'s folder: a new one (`id` empty) gets an id made from its name (a random one when no letter fits), not taken, and no launch keys; an edit keeps the launch keys, changes only the keys and files that differ, refused [`disk::Stale`] past `a.version`, or when one of its files is there but can't be read.
pub fn save(config: &Path, data: &Path, a: Agent) -> io::Result<Agent> {
    if !a.id.is_empty() {
        let home = home(config, &a.id)?;
        return save_in(config, data, &home, a);
    }
    let (id, _held) = added(config, a)?;
    find(Some(config), data, &id)
}

/// [`save`]s an edit of the agent whose folder is `home`: `NotFound` when that one was archived, deleted or replaced since.
pub fn save_in(config: &Path, data: &Path, home: &Home, a: Agent) -> io::Result<Agent> {
    let (id, _held) = edited(home, a)?;
    find(Some(config), data, &id)
}

fn added(config: &Path, mut a: Agent) -> io::Result<(String, fs::File)> {
    a.id = fresh_id(config, &a.name)?;
    let (a, toml) = checked(a, Agent::default(), "")?;
    let files = [
        ("agent.toml", toml.as_str()),
        ("INSTRUCTIONS.md", a.instructions.as_str()),
        ("CHARACTER.md", a.character.as_str()),
    ];
    let held = make(config, &a.id, &files).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => unnamed(&a.name),
        _ => e,
    })?;
    Ok((a.id, held))
}

fn edited(home: &Home, mut a: Agent) -> io::Result<(String, fs::File)> {
    let held = home.hold()?;
    let d = home.path();
    let files = FILES.map(|f| d.join(f));
    let was = texts(&files, &a.version)?;
    let ([what, ..], [card, ..]) = (&files, &was);
    let card = card.as_deref().unwrap_or_default();
    let old = parsed(card, what).map_err(refused)?;
    let mut text: toml_edit::DocumentMut = card.parse().map_err(io::Error::other)?;
    text.remove("machine");
    let whole_folder = !matches!(old.folder.as_str(), "" | "scratch")
        && whole(Path::new(&old.folder), d) == Path::new(&a.folder);
    if whole_folder {
        a.folder.clone_from(&old.folder);
    }
    let (a, toml) = checked(a, old, &text.to_string())?;
    let now = [&toml, &a.instructions, &a.character];
    for ((file, now), was) in files.iter().zip(now).zip(&was).rev() {
        if was.as_ref() != Some(now) {
            crate::write_inside(file, now.as_bytes())?;
        }
    }
    Ok((a.id, held))
}

fn checked(a: Agent, old: Agent, text: &str) -> io::Result<(Agent, String)> {
    let set: toml::Table = toml::from_str(text).map_err(io::Error::other)?;
    let was = Agent {
        style: style(set.contains_key("style").then_some(old.style)),
        ..old.clone()
    };
    let chief = old.role == Role::Chief;
    let mut a = kept(a, old);
    if chief {
        a.role = Role::Chief;
    } else if a.role == Role::Chief {
        return Err(refused("only cooee's own Chief has that role".to_owned()));
    }
    check(&a).map_err(refused)?;
    let toml = disk::patch(text, &card(&was), &card(&a))?;
    Ok((a, toml))
}

/// Replaces agent `id`'s `[[mcp]]` picks (#524: the phone's attach and detach), each [`mcp::Pick::within`] the old ones, changing no other key.
pub fn pick(config: &Path, data: &Path, id: &str, mcp: Vec<mcp::Pick>) -> io::Result<Agent> {
    patched(config, data, id, |old| {
        let mcp = mcp.into_iter().map(|p| p.within(&old.mcp)).collect();
        Agent { mcp, ..old }
    })
}

/// Takes connector `server` out of agent `id`'s `[[mcp]]` picks, keeping the picks saved meanwhile.
pub fn unpick(config: &Path, data: &Path, id: &str, server: &str) -> io::Result<Agent> {
    patched(config, data, id, |old| {
        let mcp = old.mcp.into_iter().filter(|p| p.server != server).collect();
        Agent { mcp, ..old }
    })
}

/// Puts agent `id` on ACP agent `agent` with its default model, effort and account; errors on an unknown id.
#[expect(clippy::missing_errors_doc, reason = "one doc line names the error")]
pub fn switched(config: &Path, data: &Path, id: &str, agent: &str) -> io::Result<Agent> {
    patched(config, data, id, on(agent))
}

/// `agent.toml` text `toml` put on ACP agent `agent` as [`switched`] does, for a bot not made yet.
pub fn on_agent(toml: &str, agent: &str) -> io::Result<String> {
    let what = Path::new("agent.toml");
    let new = changed(toml, what, on(agent))?;
    parsed(&new, what).map_err(refused)?;
    Ok(new)
}

fn on(agent: &str) -> impl FnOnce(Agent) -> Agent {
    let agent = agent.to_owned();
    |old| Agent {
        agent,
        model: String::new(),
        effort: String::new(),
        account: None,
        ..old
    }
}

fn changed(text: &str, what: &Path, change: impl FnOnce(Agent) -> Agent) -> io::Result<String> {
    let old = parsed(text, what).map_err(refused)?;
    let new = change(old.clone());
    disk::patch(text, &card(&old), &card(&new))
}

pub(super) fn patched(
    config: &Path,
    data: &Path,
    id: &str,
    change: impl FnOnce(Agent) -> Agent,
) -> io::Result<Agent> {
    let home = home(config, id)?;
    let _held = home.hold()?;
    let what = home.path().join("agent.toml");
    let new = changed(&fs::read_to_string(&what)?, &what, change)?;
    crate::write_inside(&what, new.as_bytes())?;
    find(Some(config), data, id)
}

#[cfg(test)]
mod tests;
