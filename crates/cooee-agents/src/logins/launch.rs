//! What a persona's session launches with: its account, settings, variables, efforts and model (#503, #909, #928).

use std::{fs, path::Path};

use crate::{
    Calls as _, Launch,
    agents::{self, AUTO, Agent, DEFAULT},
    provider::{AccountSignIn, Gap, Setup, Want},
    rules::Asks,
    shed_proto::Account,
};
use serde_json::{Map, Value};

use super::{LoginError, Logins};

impl Logins {
    /// `agent`'s account (unset: `auto`; empty: no provider) and its [`Launch`] (no account: shed's own login).
    #[must_use]
    pub fn home(&self, agent: &str, account: Option<&str>) -> (String, Launch) {
        let Some(p) = self.providers.for_agent(agent) else {
            return (String::new(), Launch::default());
        };
        let account = account.filter(|a| !a.is_empty()).unwrap_or(AUTO).to_owned();
        let named = |a: &Account| a.name != DEFAULT;
        let on = match account.as_str() {
            DEFAULT => None,
            AUTO => (self.shed.accounts(Some(&p.spec().name)))
                .is_ok_and(|all| all.iter().any(named))
                .then(|| account.clone()),
            _ => Some(account.clone()),
        };
        let launch = Launch {
            account: on,
            ..Launch::default()
        };
        (account, launch)
    }

    /// `agent`'s sign-in on `account` (unset: `auto`, its best account) as shed's `account.ls` last checked it; none: no provider, or none checked.
    #[must_use]
    pub fn sign_in(&self, agent: &str, account: Option<&str>) -> Option<AccountSignIn> {
        let p = self.providers.for_agent(agent)?;
        let all = self.shed.accounts(Some(&p.spec().name)).ok()?;
        let account = account.filter(|a| !a.is_empty()).unwrap_or(AUTO);
        let rank = |s: &AccountSignIn| match s {
            AccountSignIn::SignedOut => 0,
            AccountSignIn::Limited => 1,
            AccountSignIn::Drifted => 2,
            AccountSignIn::Ready => 3,
        };
        let on = all
            .into_iter()
            .filter(|a| a.checked_at.is_some() && (account == AUTO || a.name == account));
        on.map(|a| AccountSignIn::of(&a)).max_by_key(rank)
    }

    /// # Errors [`LoginError::Refused`] when `agent` is signed out on `account` (#928): it would start nothing.
    pub fn ready(&self, agent: &str, account: Option<&str>) -> Result<(), LoginError> {
        if self.sign_in(agent, account) == Some(AccountSignIn::SignedOut) {
            let provider = self.provider_name(agent);
            return Err(LoginError::Refused(format!(
                "{provider} is signed out: sign in first"
            )));
        }
        Ok(())
    }

    /// How agent `agent`'s provider sets up a persona session for `want` (#503); none: no provider signs it in.
    #[must_use]
    pub fn session(&self, agent: &str, want: &Want) -> Option<Setup> {
        Some(self.providers.for_agent(agent)?.session(want))
    }

    /// The variable and folder of a persona's own config home under `run` (#909); none where shed's record of `agent` gives none, or it can't be made (noted).
    #[must_use]
    pub fn own_home(&self, agent: &str, run: &Path) -> Option<(String, String)> {
        let record = self.providers.record(agent)?;
        let owner = crate::env_var("HOME")?;
        match crate::provider::own_home(record, Path::new(&owner), run) {
            Ok(home) => home.map(|(var, home)| (var, home.display().to_string())),
            Err(e) => {
                crate::note!("cooee: {agent}: own config home: {e}");
                None
            }
        }
    }

    /// What a persona session of `agent` can't be told, on its default login (#536: the agent picker's lines).
    #[must_use]
    pub fn gaps(&self, agent: &str) -> Vec<Gap> {
        let want = Want {
            brief: "",
            off: &[],
            asks: Asks::Risky,
            run: Path::new(""),
        };
        let setup = self.session(agent, &want);
        setup.unwrap_or_else(|| Setup::plain(&want)).gaps
    }

    /// # Errors [`LoginError::Refused`] for settings its provider can't take, an unreadable settings file or a missing secret.
    pub fn agent(
        &self,
        a: &Agent,
        (account, meta): (Option<&str>, Option<Value>),
        data: &Path,
    ) -> Result<(String, Launch), LoginError> {
        let refused = |why: String| LoginError::Refused(why);
        let (account, mut launch) = self.home(&a.agent, a.account.as_deref().or(account));
        launch.meta = meta;
        if let Some(settings) = &a.settings {
            let provider = self.providers.for_agent(&a.agent);
            let key = provider.map(|p| p.spec().settings.as_str());
            let Some(key) = key.filter(|k| !k.is_empty()) else {
                return Err(refused(format!(
                    "this profile's guard can't run with {}: its ACP adapter takes no settings",
                    a.agent
                )));
            };
            launch.meta = Some(with_settings(launch.meta.take(), key, settings).map_err(refused)?);
        }
        let (plain, secret) = agents::env(a, data).map_err(refused)?;
        launch.env.extend(plain.into_iter().chain(secret));
        launch.policy.clone_from(&a.policy);
        Ok((account, launch))
    }

    /// The efforts shed's record of `agent` offers (#553 row 34).
    #[must_use]
    pub fn efforts(&self, agent: &str) -> Vec<String> {
        let r = self.providers.record(agent);
        r.map_or_else(Vec::new, |r| r.efforts.clone())
    }

    /// What a background run of `agent` picks when it names none (#219): its provider's cheapest model and lowest effort (empty: the agent's own).
    #[must_use]
    pub fn cheapest(&self, agent: &str) -> (String, String) {
        let p = self.providers.for_agent(agent).map(|p| p.spec());
        p.map_or_else(Default::default, |s| {
            let efforts = self.efforts(agent);
            (
                s.cheapest.clone(),
                efforts.first().cloned().unwrap_or_default(),
            )
        })
    }

    /// # Errors [`LoginError::Refused`] for an effort shed's record of `agent` doesn't offer; else the `run`'s effort.
    pub fn effort(&self, agent: &str, effort: &str) -> Result<Option<String>, LoginError> {
        if effort.is_empty() {
            return Ok(None);
        }
        if !self.efforts(agent).iter().any(|e| e == effort) {
            return Err(LoginError::Refused(format!(
                "{agent} offers no effort {effort:?}"
            )));
        }
        Ok(Some(effort.to_owned()))
    }
}

fn with_settings(meta: Option<Value>, key: &str, settings: &Path) -> Result<Value, String> {
    let file = if settings.is_dir() {
        settings.join("settings.json")
    } else {
        settings.to_path_buf()
    };
    let read = fs::read(&file).ok();
    let Some(Value::Object(read)) = read.and_then(|b| serde_json::from_slice(&b).ok()) else {
        return Err(format!("{}: no settings object", file.display()));
    };
    let mut meta = meta.unwrap_or_else(|| Value::Object(Map::new()));
    let mut at = &mut meta;
    for k in key.split('.') {
        if !at.is_object() {
            *at = Value::Object(Map::new());
        }
        let Value::Object(o) = at else {
            break;
        };
        at = o.entry(k).or_insert_with(|| Value::Object(Map::new()));
    }
    match at {
        Value::Object(o) => o.extend(read),
        other => *other = Value::Object(read),
    }
    Ok(meta)
}
