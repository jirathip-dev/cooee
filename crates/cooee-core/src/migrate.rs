//! The move of an older install's `personas/`, `profiles/` and `routines.json` into `agents/` and `routines.toml` (`cooee config migrate`): planned as data, backed up, never deleting.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::Deserialize;

use crate::routines::{self, Routine};

mod agents;

/// Where an install is in the move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Fresh,
    Done,
    LeftOver,
    Old,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Write {
        to: PathBuf,
        from: Vec<PathBuf>,
        bytes: Vec<u8>,
        note: String,
    },
    Copy {
        to: PathBuf,
        from: PathBuf,
    },
    Warn(String),
    Backup {
        from: PathBuf,
        to: PathBuf,
    },
}

/// The move, as data: `--dry-run` prints its lines, a run logs the same.
#[derive(Debug)]
pub struct Plan {
    state: State,
    steps: Vec<Step>,
    config: PathBuf,
    data: PathBuf,
    agents: usize,
    routines: usize,
}

#[derive(Deserialize)]
struct OldRoutines {
    routines: Vec<Routine>,
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(files_under(&p));
        } else {
            out.push(p);
        }
    }
    out.sort();
    out
}

fn tomls(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    out.retain(|p| p.is_file() && p.extension().is_some_and(|e| e == "toml"));
    out.sort();
    out
}

fn stem(p: &Path) -> &str {
    p.file_stem().and_then(|s| s.to_str()).unwrap_or("")
}

/// The move of the install with config folder `config` and data folder `data`, its backups dated `today`.
#[must_use]
pub fn plan(config: &Path, data: &Path, today: &str) -> Plan {
    let mut old = Vec::new();
    for p in [
        config.join("personas"),
        config.join("profiles"),
        data.join("personas"),
        data.join("routines.json"),
    ] {
        if p.exists() && !old.contains(&p) {
            old.push(p);
        }
    }
    let mut plan = Plan {
        state: State::Fresh,
        steps: Vec::new(),
        config: config.to_owned(),
        data: data.to_owned(),
        agents: 0,
        routines: 0,
    };
    if config.join("agents").exists() {
        plan.state = if old.is_empty() {
            State::Done
        } else {
            State::LeftOver
        };
        for o in &old {
            let o = plan.show(o);
            plan.warn(format!(
                "left over {o}: agents/ exists, so it was not migrated; move agents/ away and run `cooee config migrate`"
            ));
        }
        return plan;
    }
    if old.is_empty() {
        return plan;
    }
    plan.state = State::Old;
    plan.agents();
    plan.routines();
    for from in old {
        let name = from
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let mut to = from.with_file_name(format!("{name}.bak-{today}"));
        for n in 2.. {
            if !to.exists() {
                break;
            }
            to = from.with_file_name(format!("{name}.bak-{today}-{n}"));
        }
        plan.steps.push(Step::Backup { from, to });
    }
    plan
}

impl Plan {
    /// Where the install is.
    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    fn show(&self, p: &Path) -> String {
        match (p.strip_prefix(&self.config), p.strip_prefix(&self.data)) {
            (Ok(rel), _) => rel.display().to_string(),
            (_, Ok(rel)) => format!("<data>/{}", rel.display()),
            _ => p.display().to_string(),
        }
    }

    fn warn(&mut self, why: String) {
        self.steps.push(Step::Warn(why));
    }

    fn write(&mut self, to: PathBuf, from: &[PathBuf], bytes: Vec<u8>, note: String) {
        let from = from.to_vec();
        self.steps.push(Step::Write {
            to,
            from,
            bytes,
            note,
        });
    }

    fn routines(&mut self) {
        let file = self.data.join("routines.json");
        let Ok(bytes) = fs::read(&file) else { return };
        let Ok(old) = serde_json::from_slice::<OldRoutines>(&bytes) else {
            let shown = self.show(&file);
            return self.warn(format!(
                "{shown}: it doesn't parse; its routines stay in the backup"
            ));
        };
        let (toml_at, runs_at) = (
            self.config.join("routines.toml"),
            self.data.join("routine-runs.json"),
        );
        if let Some(there) = [&toml_at, &runs_at].into_iter().find(|p| p.exists()) {
            let (shown, there) = (self.show(&file), self.show(there));
            return self.warn(format!(
                "{shown}: {there} exists, so it was not migrated; its routines stay in the backup"
            ));
        }
        let (toml, runs) = routines::files(&old.routines, &[], None);
        self.routines = old.routines.len();
        let note = format!(" ({} routines)", self.routines);
        let from = [file];
        self.write(toml_at, &from, toml.into_bytes(), note);
        self.write(runs_at, &from, runs, String::new());
    }

    fn line(&self, s: &Step) -> String {
        match s {
            Step::Write { to, from, note, .. } => {
                let from: Vec<String> = from.iter().map(|f| self.show(f)).collect();
                format!(
                    "write  {:<36} from {}{note}",
                    self.show(to),
                    from.join(", ")
                )
            }
            Step::Copy { to, from } => {
                format!("copy   {:<36} from {}", self.show(to), self.show(from))
            }
            Step::Warn(why) => format!("warn   {why}"),
            Step::Backup { from, to } => format!("backup {} -> {}", self.show(from), self.show(to)),
        }
    }

    fn summary(&self) -> Option<String> {
        let n = (self.agents, self.routines);
        (self.state == State::Old)
            .then(|| format!("{} agents, {} routines; nothing is deleted", n.0, n.1))
    }

    /// What it does, one line per step: names files and keys, never a value.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut out: Vec<String> = self.steps.iter().map(|s| self.line(s)).collect();
        out.extend(self.summary());
        out
    }

    /// Does it, logging each line as it goes: stages every file, commits them by renames (the routines files, then `agents/`), then the backups.
    ///
    /// A failure while staging leaves the install as it was; a rerun after a later failure never overwrites what was committed.
    pub fn apply(self, mut log: impl FnMut(&str)) -> io::Result<()> {
        if self.state != State::Old {
            self.lines().iter().for_each(|l| log(l));
            return Ok(());
        }
        let staged = self.config.join("agents.migrating");
        let loose = match self.stage(&staged, &mut log) {
            Ok(loose) => loose,
            Err(e) => {
                fs::remove_dir_all(&staged).ok();
                self.loose()
                    .iter()
                    .for_each(|(_, at)| drop(fs::remove_file(at)));
                return Err(e);
            }
        };
        for (to, at) in loose {
            fs::rename(at, to)?;
        }
        fs::rename(&staged, self.config.join("agents"))?;
        for s in &self.steps {
            match s {
                Step::Backup { from, to } => fs::rename(from, to)?,
                Step::Warn(_) => {}
                _ => continue,
            }
            log(&self.line(s));
        }
        self.summary().iter().for_each(|l| log(l));
        Ok(())
    }

    /// Where each written file outside `agents/` is staged: beside it, as `<name>.migrating`.
    fn loose(&self) -> Vec<(PathBuf, PathBuf)> {
        let agents = self.config.join("agents");
        self.steps
            .iter()
            .filter_map(|s| match s {
                Step::Write { to, .. } if !to.starts_with(&agents) => Some(to.clone()),
                _ => None,
            })
            .map(|to| {
                let mut name = to.file_name().unwrap_or_default().to_owned();
                name.push(".migrating");
                let at = to.with_file_name(name);
                (to, at)
            })
            .collect()
    }

    fn stage(
        &self,
        staged: &Path,
        log: &mut impl FnMut(&str),
    ) -> io::Result<Vec<(PathBuf, PathBuf)>> {
        match fs::remove_dir_all(staged) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let (agents, loose) = (self.config.join("agents"), self.loose());
        let at = |to: &Path| {
            loose.iter().find(|(t, _)| t == to).map_or_else(
                || {
                    to.strip_prefix(&agents)
                        .map_or_else(|_| to.to_owned(), |rel| staged.join(rel))
                },
                |(_, at)| at.clone(),
            )
        };
        fs::create_dir_all(staged)?;
        for s in &self.steps {
            match s {
                Step::Write { to, bytes, .. } => crate::write_private(&at(to), bytes)?,
                Step::Copy { to, from } => {
                    fs::create_dir_all(at(to).parent().unwrap_or(staged))?;
                    fs::copy(from, at(to))?;
                }
                Step::Warn(_) | Step::Backup { .. } => continue,
            }
            log(&self.line(s));
        }
        Ok(loose)
    }
}
