use std::{fs, io, path::Path};

use super::{
    Agent, FILES, Home, Role, check, dir, find, home, kept::kept, parse, refused, slug, style,
    whole,
};
use crate::{disk, mcp};

fn card(a: &Agent) -> String {
    let card = Agent {
        id: String::new(),
        character: String::new(),
        instructions: String::new(),
        version: String::new(),
        ..a.clone()
    };
    crate::toml_text(&serde_json::to_value(card).unwrap_or_default())
}

#[must_use]
pub fn files(a: &Agent) -> [(&'static str, Vec<u8>); 3] {
    [
        ("agent.toml", card(a).into_bytes()),
        ("INSTRUCTIONS.md", a.instructions.clone().into_bytes()),
        ("CHARACTER.md", a.character.clone().into_bytes()),
    ]
}

fn fresh_id(config: &Path, name: &str) -> io::Result<String> {
    let mut id = slug(name);
    if id.is_empty() && !name.trim().is_empty() {
        id = format!("bot-{}", crate::hex(&crate::random(4)?));
    }
    if id.is_empty() || dir(config, &id).exists() {
        return Err(refused(format!("{name:?} needs a name of its own")));
    }
    Ok(id)
}

/// Saves `a`'s folder: a new one (`id` empty) gets an id made from its name (a random one when no letter fits), not taken, and no launch keys; an edit keeps the launch keys, changes only the keys and files that differ, refused [`disk::Stale`] past `a.version`.
pub fn save(config: &Path, data: &Path, mut a: Agent) -> io::Result<Agent> {
    let (old, text) = if a.id.is_empty() {
        a.id = fresh_id(config, &a.name)?;
        (Agent::default(), String::new())
    } else {
        let d = home(config, &a.id)?.path().to_path_buf();
        let files = FILES.map(|f| d.join(f));
        let [what, ..] = &files;
        if !a.version.is_empty() && a.version != disk::version(&files) {
            return Err(io::Error::other(disk::Stale(what.display().to_string())));
        }
        let old = parse(what).map_err(refused)?;
        let mut text: toml_edit::DocumentMut = fs::read_to_string(what)?
            .parse()
            .map_err(io::Error::other)?;
        text.remove("machine");
        let whole_folder = !matches!(old.folder.as_str(), "" | "scratch")
            && whole(Path::new(&old.folder), &d) == Path::new(&a.folder);
        if whole_folder {
            a.folder.clone_from(&old.folder);
        }
        (old, text.to_string())
    };
    let set: toml::Table = toml::from_str(&text).map_err(io::Error::other)?;
    let was = Agent {
        style: style(set.contains_key("style").then_some(old.style)),
        ..old.clone()
    };
    let chief = old.role == Role::Chief;
    a = kept(a, old);
    if chief {
        a.role = Role::Chief;
    } else if a.role == Role::Chief {
        return Err(refused("only cooee's own Chief has that role".to_owned()));
    }
    check(&a).map_err(refused)?;
    let d = dir(config, &a.id);
    let toml = disk::patch(&text, &card(&was), &card(&a))?;
    let new = [&toml, &a.instructions, &a.character];
    for (file, text) in FILES.map(|f| d.join(f)).into_iter().zip(new) {
        if fs::read_to_string(&file).ok().as_ref() != Some(text) {
            crate::write_private(&file, text.as_bytes())?;
        }
    }
    find(Some(config), data, &a.id)
}

/// Replaces agent `id`'s `[[mcp]]` picks (#524: the phone's attach and detach), each [`mcp::Pick::within`] the old ones, changing no other key.
pub fn pick(config: &Path, data: &Path, id: &str, mcp: Vec<mcp::Pick>) -> io::Result<Agent> {
    patched(config, data, id, |old| {
        let mcp = mcp.into_iter().map(|p| p.within(&old.mcp)).collect();
        Agent { mcp, ..old }
    })
}

/// Puts agent `id` on ACP agent `agent` with its default model, effort and account; errors on an unknown id.
#[expect(clippy::missing_errors_doc, reason = "one doc line names the error")]
pub fn switched(config: &Path, data: &Path, id: &str, agent: &str) -> io::Result<Agent> {
    patched(config, data, id, |old| Agent {
        agent: agent.to_owned(),
        model: String::new(),
        effort: String::new(),
        account: None,
        ..old
    })
}
pub(super) fn patched(
    config: &Path,
    data: &Path,
    id: &str,
    change: impl FnOnce(Agent) -> Agent,
) -> io::Result<Agent> {
    let what = home(config, id)?.path().join("agent.toml");
    let text = fs::read_to_string(&what)?;
    let old = parse(&what).map_err(refused)?;
    let new = change(old.clone());
    crate::write_private(
        &what,
        disk::patch(&text, &card(&old), &card(&new))?.as_bytes(),
    )?;
    find(Some(config), data, id)
}

/// Agent `id`'s folder, refused when it can't be deleted: Chief's, or none.
pub fn removable(config: &Path, id: &str) -> io::Result<Home> {
    let h = home(config, id)?;
    if parse(&h.path().join("agent.toml")).is_ok_and(|a| a.role == Role::Chief) {
        return Err(refused(
            "Chief can't be deleted: rename it instead.".to_owned(),
        ));
    }
    Ok(h)
}

/// Deletes agent `id`'s whole folder; its chats stay.
pub fn remove(config: &Path, id: &str) -> io::Result<()> {
    fs::remove_dir_all(removable(config, id)?.path())
}
