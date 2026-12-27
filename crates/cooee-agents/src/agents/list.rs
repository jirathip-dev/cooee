use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use cooee_base::note_retired;

use super::{Agent, Role, Style, check, is_id, whole};
use crate::disk;

pub(super) fn refused(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

pub(super) fn parse(file: &Path) -> Result<Agent, String> {
    parsed(&text_of(fs::read(file))?, file)
}

fn text_of(read: io::Result<Vec<u8>>) -> Result<String, String> {
    let text = read.map_err(|e| e.kind().to_string())?;
    String::from_utf8(text).map_err(|_| io::ErrorKind::InvalidData.to_string())
}

pub(super) fn parsed(text: &str, file: &Path) -> Result<Agent, String> {
    let line = |e: toml::de::Error| {
        let at = e.span().map_or(0, |s| s.start);
        format!(
            "line {}: not a valid agent.toml",
            text[..at].matches('\n').count() + 1
        )
    };
    let a: Agent = toml::from_str(text).map_err(line)?;
    let table: toml::Table = toml::from_str(text).map_err(line)?;
    if let Some(k) = ["id", "character", "instructions", "version"]
        .into_iter()
        .find(|k| table.contains_key(*k))
    {
        return Err(format!(
            "`{k}` isn't a key: the id is the folder's name, the prose its Markdown files"
        ));
    }
    check(&a)?;
    note_retired(a.sites, "sites", file);
    note_retired(a.desk, "desk", file);
    note_retired(a.plugins, "plugins", file);
    note_retired(a.fleets, "fleets", file);
    note_retired(a.profile, "profile", file);
    Ok(Agent {
        style: style(table.contains_key("style").then_some(a.style)),
        notify: Some(a.notify_level()),
        ..a
    })
}

#[must_use]
pub fn style(set: Option<Style>) -> Style {
    set.unwrap_or(Style::Chat)
}
pub(super) const FILES: [&str; 3] = ["agent.toml", "INSTRUCTIONS.md", "CHARACTER.md"];

fn load(d: &Path, id: &str) -> Result<Agent, String> {
    let files = FILES.map(|f| d.join(f));
    let (read, version) = disk::read(&files);
    let [card, instructions, character] = read.map(text_of);
    let a = parsed(&card?, &d.join("agent.toml"))?;
    if a.role == Role::Chief && id != super::CHIEF {
        return Err("only cooee's own Chief, folder chief, has role chief".to_owned());
    }
    let folder = match a.folder.as_str() {
        "" | "scratch" => a.folder.clone(),
        f => whole(Path::new(f), d).display().to_string(),
    };
    Ok(Agent {
        id: id.to_owned(),
        character: character.unwrap_or_default(),
        instructions: instructions.unwrap_or_default(),
        settings: a.settings.as_deref().map(|s| whole(s, d)),
        folder,
        version,
        ..a
    })
}

/// The owner's agents by id: each folder under `<config>/agents/` with an id for its name and an `agent.toml`.
#[must_use]
pub fn list(config: Option<&Path>, _data: &Path) -> Vec<Agent> {
    let mut out = Vec::new();
    let root = config.map(|c| c.join("agents"));
    for d in root.iter().flat_map(fs::read_dir).flatten().flatten() {
        let (d, name) = (d.path(), d.file_name());
        let Some(id) = name.to_str().filter(|n| is_id(n)) else {
            continue;
        };
        if !d.join("agent.toml").is_file() {
            continue;
        }
        match load(&d, id) {
            Ok(a) => out.push(a),
            Err(e) => crate::note!("cooee: {}: {e}", d.join("agent.toml").display()),
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// What [`list`] reads, each path with its modified time and size: an equal stamp lists the same agents.
#[must_use]
pub fn stamp(config: Option<&Path>, _data: &Path) -> Vec<(PathBuf, Option<(SystemTime, u64)>)> {
    let root = config.map(|c| c.join("agents"));
    let dirs = root.iter().flat_map(fs::read_dir).flatten().flatten();
    let files = dirs.flat_map(|d| FILES.map(|f| d.path().join(f)));
    let paths = root.clone().into_iter().chain(files);
    let seen = |p: PathBuf| {
        let m = fs::metadata(&p).ok();
        let m = m.and_then(|m| Some((m.modified().ok()?, m.len())));
        (p, m)
    };
    paths.map(seen).collect()
}

/// The owner's agent `id`.
pub fn find(config: Option<&Path>, data: &Path, id: &str) -> io::Result<Agent> {
    let found = list(config, data).into_iter().find(|a| a.id == id);
    found.ok_or_else(|| refused(format!("no persona {id}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_naming_the_retired_plugins_and_profile_loads_only_with_its_own_agent() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-retired-agent-{}", std::process::id())),
        );
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("agent.toml");
        let old = "name = \"Kai\"\nplugins = [\"drover\"]\nprofile = \"drover/default\"\n";
        fs::write(&file, format!("{old}agent = \"fake-acp\"\n")).unwrap();
        let a = parse(&file).unwrap();
        assert!(a.plugins.named() && a.profile.named());
        let saved = serde_json::to_string(&a).unwrap();
        assert!(
            !saved.contains("plugins") && !saved.contains("profile"),
            "{saved}"
        );
        fs::write(&file, old).unwrap();
        assert_eq!(parse(&file).unwrap_err(), "`name` and `agent` are needed");
        fs::remove_dir_all(&dir).unwrap();
    }
}
