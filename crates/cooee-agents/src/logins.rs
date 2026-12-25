use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError, atomic::AtomicU64},
    thread,
};

use crate::{
    Calls as _, Provider, Providers, Shed, ShedError, Spec,
    shed_proto::{Account, AccountAdd},
};

mod answer;
mod kept;
mod launch;
mod sign_in;
mod sign_out;
#[cfg(test)]
mod tests;

pub use cooee_proto::logins::{SignInStep, View};
use sign_in::Open;

/// Why a sign-in step was refused: cooee's own reason, or shed's.
#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    #[error("{0}")]
    Refused(String),
    #[error(transparent)]
    Shed(#[from] ShedError),
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A provider as the sign-ins sheet shows it: its accounts as shed last read them, `default` first.
#[derive(Debug, Clone)]
pub struct Sheet {
    /// The provider.
    pub provider: Spec,
    /// Its accounts (`account.ls`).
    pub accounts: Vec<Account>,
}

/// The providers and their logins; shed keeps the accounts.
pub struct Logins {
    shed: Shed,
    providers: Providers,
    live: Mutex<BTreeMap<String, Open>>,
    turns: AtomicU64,
}

impl Logins {
    /// The providers' logins on `shed`, which adopts an older cooee's `data/accounts` in place.
    #[must_use]
    pub fn new(shed: Shed, providers: Providers, data: &Path) -> Arc<Self> {
        let logins = Arc::new(Self {
            shed,
            providers,
            live: Mutex::default(),
            turns: AtomicU64::default(),
        });
        let (adopting, data) = (Arc::clone(&logins), data.join("accounts"));
        thread::spawn(move || adopting.adopt(&data));
        logins
    }

    fn adopt(&self, data: &Path) {
        for p in self.providers.iter() {
            let provider = &p.spec().name;
            let mut found: BTreeMap<String, AccountAdd> = BTreeMap::new();
            for e in fs::read_dir(data.join(provider))
                .into_iter()
                .flatten()
                .flatten()
            {
                let Ok(file) = e.file_name().into_string() else {
                    continue;
                };
                let (name, token) = file
                    .strip_suffix(".token")
                    .map_or((file.as_str(), false), |n| (n, true));
                let path = e.path();
                if name.starts_with('.') || !(token || path.is_dir()) {
                    continue;
                }
                let add = found.entry(name.to_owned()).or_insert_with(|| AccountAdd {
                    provider: provider.clone(),
                    name: name.to_owned(),
                    ..AccountAdd::default()
                });
                if token {
                    add.token_file = Some(path);
                } else {
                    add.folder = Some(fs::read_link(&path).unwrap_or(path));
                }
            }
            for add in found.values() {
                if let Err(e) = self.shed.account_add(add) {
                    crate::note!("cooee: handing {provider}/{} to shed: {e}", add.name);
                }
            }
        }
    }

    /// Every provider with its accounts as shed last read them.
    #[must_use]
    pub fn sheets(&self) -> Vec<Sheet> {
        let all = self.shed.accounts(None).unwrap_or_else(|e| {
            crate::note!("cooee: account.ls: {e}");
            Vec::new()
        });
        let sheet = |p: &Arc<dyn Provider>| Sheet {
            provider: p.spec().clone(),
            accounts: (all
                .iter()
                .filter(|a| a.provider == self.accounts_of(p.spec())))
            .cloned()
            .collect(),
        };
        self.providers.iter().map(sheet).collect()
    }

    /// The name of ACP agent `agent`'s provider, else the agent's own without `-acp`.
    #[must_use]
    pub fn provider_name(&self, agent: &str) -> String {
        self.providers.for_agent(agent).map_or_else(
            || agent.strip_suffix("-acp").unwrap_or(agent).to_owned(),
            |p| p.spec().name.clone(),
        )
    }

    /// The name of ACP agent `agent`'s provider; none: no provider signs it in.
    #[must_use]
    pub fn provider_of(&self, agent: &str) -> Option<String> {
        Some(self.providers.for_agent(agent)?.spec().name.clone())
    }

    fn accounts_of<'a>(&'a self, spec: &'a Spec) -> &'a str {
        let known = (self.providers.record(&spec.agent)).map(|r| r.agent.as_str());
        known.filter(|n| !n.is_empty()).unwrap_or(&spec.name)
    }

    fn provider(&self, name: &str) -> Result<&Arc<dyn Provider>, LoginError> {
        let accounts = |p: &&Arc<dyn Provider>| self.accounts_of(p.spec()) == name;
        (self.providers.iter().find(accounts))
            .or_else(|| self.providers.named(name))
            .ok_or_else(|| LoginError::Refused(format!("no provider {name}")))
    }
}
