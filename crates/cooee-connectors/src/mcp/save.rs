use std::{fs, io, path::Path};

use super::{Server, var};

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
