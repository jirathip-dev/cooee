use std::{
    fs, io,
    path::Path,
    sync::{Mutex, PoisonError},
};

use super::{Server, check, var};

/// Config `text` with its `mcp` entries (`[[mcp]]` tables and their subtables, or an inline `mcp = [..]`) replaced by
/// `tables`, every other line kept; text that isn't TOML is an error, so nothing in it is lost.
pub(super) fn with_tables(text: &str, tables: &[String]) -> io::Result<String> {
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("config: {e}")))?;
    let old = doc.remove("mcp");
    let above = old.as_ref().and_then(toml_edit::Item::as_array_of_tables);
    let above = above.into_iter().flat_map(|a| a.iter());
    let notes: String = above
        .filter_map(|t| t.decor().prefix().and_then(toml_edit::RawString::as_str))
        .flat_map(str::lines)
        .map(str::trim)
        .filter(|l| l.starts_with('#'))
        .map(|n| ["\n", n].concat())
        .collect();
    let mut out: String = tables
        .iter()
        .map(|t| ["\n\n[[mcp]]\n", t.as_str()].concat())
        .collect();
    if tables.is_empty() {
        out = notes;
    } else {
        out.insert_str(1, &notes);
    }
    let kept = doc.to_string();
    Ok(format!("{}{out}", kept.trim_end()).trim_start().to_owned() + "\n")
}

fn read(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        text => text,
    }
}

/// Writes the registry `servers` into the config file at `path`, replacing only its `[[mcp]]` tables.
pub fn save(path: &Path, servers: &[Server]) -> io::Result<()> {
    let tables: Vec<String> = servers.iter().map(Server::toml).collect();
    crate::write_private(path, with_tables(&read(path)?, &tables)?.as_bytes())
}

/// Saves secret `name` (see [`crate::secrets::set`]).
pub fn set_secret(data: &Path, name: &str, value: &str) -> io::Result<()> {
    if !var(name) || value.is_empty() || value.contains(['\n', '\r']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a secret is a NAME and one line",
        ));
    }
    crate::secrets::set(data, name, value)
}

/// Resolves reference `r`: `env:<NAME>` from the Mac's environment, `secret:<NAME>` from [`crate::secrets::get`].
pub fn resolve(r: &str, data: &Path) -> Result<String, String> {
    if let Some(n) = r.strip_prefix("env:") {
        return crate::env_var(n)
            .and_then(|v| v.into_string().ok())
            .ok_or_else(|| format!("env:{n} isn't set on the Mac"));
    }
    let n = r.strip_prefix("secret:").ok_or("not a reference")?;
    crate::secrets::get(data, n)
        .map_err(|e| format!("secret:{n}: {e}"))?
        .ok_or_else(|| format!("secret:{n} isn't saved: set it in settings › mcp servers"))
}

/// The registry, read from config file `config` now (none: no config file, no servers).
pub fn load(config: Option<&Path>) -> Result<Vec<Server>, String> {
    let Some(c) = config else {
        return Ok(Vec::new());
    };
    crate::Config::load(c)
        .map(|c| c.mcp)
        .map_err(|e| e.to_string())
}

static REGISTRY: Mutex<()> = Mutex::new(());

/// Changes the registry of config file `config` with `f` (its sentence on success), checks and saves it.
pub fn edit(
    config: Option<&Path>,
    f: impl FnOnce(&mut Vec<Server>) -> Result<String, String>,
) -> Result<String, String> {
    let _held = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(c) = config else {
        return Err("there is no config file to save MCP servers in".to_owned());
    };
    let mut list = load(Some(c))?;
    let said = f(&mut list)?;
    check(&list)?;
    save(c, &list).map_err(|e| format!("{}: {e}", c.display()))?;
    Ok(said)
}

/// Adds `s` to the registry, off (an agent's proposal, or the phone's `+ server`, both after Face ID).
pub fn add(config: Option<&Path>, s: Server) -> Result<String, String> {
    edit(config, |list| {
        if list.iter().any(|o| o.name == s.name) {
            return Err(format!(
                "there is an MCP server {} already: change it on the Mac",
                s.name
            ));
        }
        let said = format!(
            "added {}, off: turn it on in settings › mcp servers",
            s.name
        );
        list.push(Server {
            enabled: false,
            ..s
        });
        Ok(said)
    })
}
