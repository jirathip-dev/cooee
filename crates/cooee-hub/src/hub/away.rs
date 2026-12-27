#[cfg(test)]
pub(super) mod tests;

use std::path::{Path, PathBuf};

use cooee_core::{
    Body, Calls as _, Item, ShedError, Thread,
    agents::{Agent, is_id},
    computer::Place,
    shed_proto::{ErrorCode, ExecParams},
};
use serde_json::{Value, json};

use super::{Hub, HubError, Recipe, Seed, lock, refused};

const HOME: &str = "/home/bot";
const AGENTS: [&str; 1] = ["claude-acp"];
const TOOLS: &str = "/usr/local/bin/cooee-tools";
const BROWSER: &str = "/usr/local/bin/cooee-browser";
pub(super) const SCREEN: &str = "Browser";
pub(super) const OFF: &str = "The bots' computer is off or still starting. Try again in a minute, or turn it on with `cooee computer up` on the Mac.";
const PART: usize = 4 << 20;

pub(super) struct State {
    pub(super) place: Place,
}

impl State {
    pub(super) fn open(seed: &Seed<'_>) -> Self {
        Self {
            place: Place::new(seed.data, &seed.config.instance),
        }
    }
}

/// Where `a` works on the bots' computer while its agent is one that can run there; none: it has a folder on this Mac.
#[must_use]
pub fn folder(a: &Agent) -> Option<PathBuf> {
    let may = a.work_folder().is_none() && is_id(&a.id);
    may.then(|| Path::new(HOME).join(&a.id))
}

pub(super) fn runs_there(agent: &str) -> bool {
    AGENTS.contains(&agent)
}

pub(super) fn machine(terminal: &str) -> Option<&str> {
    terminal.split_once('/').map(|(machine, _)| machine)
}

pub(super) fn key_ended(items: &[Item]) -> bool {
    let last = items.iter().rev().find_map(|i| match &i.body {
        Body::Agent { stop_reason, .. } => Some(stop_reason.as_str()),
        _ => None,
    });
    last == Some("auth_error")
}

pub(super) fn tools(server: &str, chat: &str, token: &str) -> Value {
    let var = json!([{ "name": cooee_core::mcp::VAR, "value": format!("{chat} {token}") }]);
    json!({ "name": server, "command": TOOLS, "args": [server], "env": var })
}

pub(super) fn browser(bot: &str) -> Value {
    json!({ "name": SCREEN, "command": BROWSER, "args": [bot], "env": [] })
}

pub(super) fn said(e: HubError) -> HubError {
    match e {
        HubError::Shed(e) if let Some(off) = unlinked(&e) => HubError::Refused(off.to_owned()),
        e => e,
    }
}

/// What to tell the owner when `e` is shed not reaching the bots' computer.
#[must_use]
pub fn unlinked(e: &ShedError) -> Option<&'static str> {
    (e.code() == Some(ErrorCode::NoLink)).then_some(OFF)
}

pub(super) fn plain(e: &ShedError) -> String {
    unlinked(e).map_or_else(|| e.to_string(), str::to_owned)
}

pub(super) fn typed_into(thread: &Thread, name: String) -> Result<String, HubError> {
    let Some(mine) = machine(&thread.terminal) else {
        return Ok(name);
    };
    match name.split_once('/') {
        None => Ok(format!("{mine}/{name}")),
        Some((machine, rest)) if machine == mine && !rest.contains('/') => Ok(name),
        Some(_) => Err(HubError::Refused(format!(
            "{name} isn't on your computer: name a terminal you run there"
        ))),
    }
}

impl Hub {
    pub(super) fn away<'a>(&self, agent: &str, recipe: &'a Recipe) -> Option<&'a PathBuf> {
        let there = recipe.away.as_ref().filter(|_| runs_there(agent));
        there.filter(|_| self.computer_on())
    }

    pub(super) fn computer_on(&self) -> bool {
        self.areas.away.place.wanted()
    }

    pub(super) fn unplaced(&self, folder: &Path) -> bool {
        let home = cooee_core::env_var("HOME").map(PathBuf::from);
        let homes = [home.clone(), home.and_then(|h| h.canonicalize().ok())];
        folder.as_os_str().is_empty()
            || folder.starts_with(&self.scratch)
            || homes.iter().flatten().any(|home| home == folder)
    }

    pub(super) fn stays_away(&self, id: &str, agent: &str) -> Result<bool, HubError> {
        let away = machine(&lock(&*self.live(id)?).meta.terminal).is_some();
        if away && !runs_there(agent) {
            let why = format!("{agent} can't run on the bots' computer yet");
            return Err(HubError::Refused(why));
        }
        Ok(away)
    }

    pub(super) fn terminal(&self, name: String, away: bool) -> String {
        if away {
            format!("{}/{name}", self.areas.away.place.name())
        } else {
            name
        }
    }

    pub(super) fn make_folder(&self, terminal: &str, folder: &Path) -> Result<(), HubError> {
        let Some(machine) = machine(terminal) else {
            return std::fs::create_dir_all(folder).map_err(|e| refused(folder, &e));
        };
        let folder = folder.display().to_string();
        self.inside(machine, None, &["mkdir", "-p", "-m", "700", &folder])
            .map(drop)
    }

    pub(super) fn file_there(&self, thread: &Thread, path: &str) -> Result<Vec<u8>, HubError> {
        let gone = || HubError::Refused("send the file itself, not its path".to_owned());
        let machine = machine(&thread.terminal).ok_or_else(gone)?;
        let path = path.strip_prefix("~/").map_or_else(
            || path.to_owned(),
            |rest| Path::new(HOME).join(rest).display().to_string(),
        );
        let mut all = Vec::new();
        while all.len() <= cooee_core::FILE_MAX {
            let from = format!("+{}", all.len() + 1);
            let script = "[ -f \"$1\" ] || { echo \"$1 isn't a file\" >&2; exit 1; }; tail -c \"$2\" -- \"$1\" | head -c \"$3\"";
            let part = PART.to_string();
            let args = ["sh", "-c", script, "sh", &path, &from, &part];
            let got = self.inside(machine, thread.folder.as_deref(), &args)?;
            let last = got.len() < PART;
            all.extend(got);
            if last {
                return Ok(all);
            }
        }
        Err(HubError::Refused(format!("{path} is over 16 MB")))
    }

    fn inside(&self, machine: &str, at: Option<&Path>, cmd: &[&str]) -> Result<Vec<u8>, HubError> {
        let done = self.shed.exec(&ExecParams {
            cmd: cmd.iter().map(|&w| w.to_owned()).collect(),
            cwd: at.map(Path::to_path_buf),
            timeout: Some(10.0),
            machine: Some(machine.to_owned()),
            ..ExecParams::default()
        });
        let done = done.map_err(|e| said(e.into()))?;
        if done.code == 0 {
            return Ok(done.stdout);
        }
        let why = String::from_utf8_lossy(&done.stderr).trim().to_owned();
        Err(HubError::Refused(format!("on the bots' computer: {why}")))
    }
}
