use std::{
    path::Path,
    sync::{Mutex, PoisonError},
};

use super::{Server, check, save};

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

#[cfg(test)]
mod tests;
