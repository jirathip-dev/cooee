use std::{
    io,
    path::{Path, PathBuf},
};

use cooee_core::{Calls as _, Config, Shed, chief, provider::AccountSignIn};

use super::{Setup, step};

const FLAGS: &str = "add --chief-agent <id>";

impl Setup {
    pub(crate) fn ensure_chief(config: &Config) -> Option<String> {
        let (dir, data) = (config.dir.as_deref()?, config.data_dir()?);
        if chief::find(Some(dir), &data).is_some() {
            return None;
        }
        let shed = Shed::new(config.shed_dir.as_deref());
        let ready = |provider: &str| {
            let accounts = shed.accounts(Some(provider)).unwrap_or_default();
            accounts
                .iter()
                .any(|a| AccountSignIn::of(a) == AccountSignIn::Ready)
        };
        let agents = shed.agents().unwrap_or_default().into_iter();
        let Some(agent) = agents
            .filter(|a| a.installed.is_some())
            .find(|a| a.provider.as_ref().is_some_and(|p| ready(&p.agent)))
        else {
            return Some(
            "warn no Chief: no agent is signed in here\n     fix: sign one in, then cooee doctor --fix".to_owned(),
        );
        };
        Some(match chief::create(dir, &data, &agent.id) {
            Ok(_) => format!("made Chief with {} on this machine", agent.id),
            Err(e) => format!("warn no Chief: {e}"),
        })
    }

    /// The `--yes` pre-check: reads the config and its folders as [`Self::chief`] will (the config step only adds
    /// `port` and `allowed_hosts`), so what fails here would fail there, before anything was changed.
    pub(super) fn chief_flags(&self, path: &Path) -> Result<(), String> {
        if !self.yes || self.chief_agent.is_some() {
            return Ok(());
        }
        let unchanged = |e: String| format!("{e}\nnothing was changed");
        let config = crate::cli::load(path.exists().then_some(path), &self.instance);
        let (dir, data) = folders(&config.map_err(unchanged)?, path).map_err(unchanged)?;
        if chief::find(Some(dir), &data).is_some() {
            return Ok(());
        }
        let no = "there is no Chief yet and --yes can't pick for you";
        Err(unchanged(format!("chief: {no}: {FLAGS}")))
    }

    pub(super) fn chief(&self, config: &Config, path: &Path) -> Result<(), String> {
        let (dir, data) = folders(config, path)?;
        if step("chief", chief::find(Some(dir), &data).is_some()) {
            return Ok(());
        }
        cooee_core::say!(
            "  Chief is cooee's own persona: it sets up personas and routines for you."
        );
        let shed = Shed::new(config.shed_dir.as_deref());
        let agents = shed
            .installed()
            .unwrap_or_default()
            .into_iter()
            .map(|a| a.id);
        let agent = self.pick(
            "its agent",
            &agents.collect::<Vec<_>>(),
            self.chief_agent.as_deref(),
        )?;
        self.write(&dir.join("agents").join(chief::ID), "", || {
            let made = chief::create(dir, &data, &agent);
            made.map(drop).map_err(|e| e.to_string())
        })
    }

    fn pick(&self, what: &str, from: &[String], given: Option<&str>) -> Result<String, String> {
        if let Some(g) = given {
            let known = self.dry_run || from.iter().any(|f| f == g);
            let list = from.join(", ");
            return known
                .then(|| g.to_owned())
                .ok_or(format!("chief: {what} {g} isn't one of: {list}"));
        }
        let menu: Vec<String> = from
            .iter()
            .zip(1..)
            .map(|(f, n)| format!("{n} {f}"))
            .collect();
        loop {
            cooee_core::say!("  {what}:  {}", menu.join("   "));
            let mut line = String::new();
            if io::stdin()
                .read_line(&mut line)
                .map_err(|e| e.to_string())?
                == 0
            {
                return Err(format!("chief: no answer for {what}: {FLAGS}"));
            }
            let (line, at) = (line.trim(), line.trim().parse::<usize>().ok());
            let at = at.and_then(|n| from.get(n.checked_sub(1)?));
            if let Some(f) = at.or_else(|| from.iter().find(|f| *f == line)) {
                return Ok(f.clone());
            }
        }
    }
}

/// Where Chief lives: the config's folder, and the data folder it names (else the instance's default).
fn folders<'a>(config: &Config, path: &'a Path) -> Result<(&'a Path, PathBuf), String> {
    let data = config.data_dir().ok_or("chief: no data folder")?;
    Ok((path.parent().unwrap_or(path), data))
}
