use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use cooee_base::{note_once, note_retired};
use cooee_proto::{mcp::unread, unknown_keys};

use super::{Agent, Role, Style, check, is_id, whole};
use crate::{disk, mcp::Pick};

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
    if let Some(k) = ["id", "character", "instructions", "version", "unknown"]
        .into_iter()
        .find(|k| table.contains_key(*k))
    {
        return Err(format!(
            "`{k}` isn't a key: the id is the folder's name, the prose its Markdown files"
        ));
    }
    check(&a)?;
    let styled = table.contains_key("style");
    let keys = serde_json::to_value(table).and_then(unknown_keys::<Agent>);
    let unknown = keys.map_err(|e| format!("can't check its keys: {e}"))?;
    for k in &unknown {
        note_once(&format!("{}: unknown key `{k}` ignored", file.display()));
    }
    note_retired(a.sites, "sites", file);
    note_retired(a.desk, "desk", file);
    note_retired(a.plugins, "plugins", file);
    note_retired(a.fleets, "fleets", file);
    note_retired(a.profile, "profile", file);
    Ok(Agent {
        style: style(styled.then_some(a.style)),
        notify: Some(a.notify_level()),
        mcp: closed(a.mcp, &unknown),
        unknown,
        ..a
    })
}

fn closed(picks: Vec<Pick>, unknown: &[String]) -> Vec<Pick> {
    let picks = picks.into_iter().enumerate();
    picks
        .map(|(i, p)| Pick {
            tools: if unread(unknown, i) {
                Some(Vec::new())
            } else {
                p.tools
            },
            ..p
        })
        .collect()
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
    use crate::agents::save;

    #[test]
    fn a_bot_with_an_unknown_key_is_listed_with_a_warning_and_keeps_the_key() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-newer-agent-{}", std::process::id())),
        );
        let file = dir.join("agents/kai/agent.toml");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let toml = "name = \"Kai\"\nagent = \"one\"\nfuse = 3\n\n[[mcp]]\nserver = \"gh\"\n\n[[mcp]]\nserver = \"gl\"\ntool = [\"read\"]\n";
        fs::write(&file, toml).unwrap();
        let kai = list(Some(&dir), &dir).remove(0);
        assert_eq!(kai.unknown, ["fuse", "mcp[1].tool"]);
        assert!(kai.warning().unwrap().contains("fuse"));
        assert!(kai.mcp[0].allows("write") && !kai.mcp[1].allows("write"));
        let runs: Vec<&str> = kai.connectors().map(|p| p.server.as_str()).collect();
        assert_eq!((runs, kai.mcp.len()), (vec!["gh"], 2));
        let name = "Kay".to_owned();
        let kay = save(&dir, &dir, Agent { name, ..kai }).unwrap();
        assert_eq!(kay.unknown.len(), 2);
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            toml.replace("Kai", "Kay")
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_form_only_toml_accepts_never_hides_an_unknown_key() {
        let read = |keys: &str| {
            let text = format!("name = 'Kai'\nagent = 'one'\n{keys}\n");
            parsed(&text, Path::new("agent.toml")).unwrap()
        };
        let typo = "purpose = { role = 'hi', use = 'you', typo = 3 }";
        for mode in ["'delegate'", "{ delegate = {} }", "{ delegate = [] }"] {
            let kai = read(&format!("mode = {mode}\n{typo}"));
            assert_eq!(kai.unknown, ["purpose.typo"], "{mode}");
        }
        let rows = "mcp = [['gh', ['read'], 'main', { fuse = 1 }], ['gl', ['read']]]";
        let kai = read(&format!("{rows}\n{typo}"));
        assert_eq!(kai.unknown, ["mcp[0][3]", "purpose.typo"]);
        let runs: Vec<&str> = kai.connectors().map(|p| p.server.as_str()).collect();
        assert_eq!(runs, ["gl"], "a row with a value it can't read is off");
    }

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
