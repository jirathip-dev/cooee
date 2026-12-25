use std::{path::PathBuf, sync::Arc};

use cooee_proto::logins::label;

use super::{LoginError, Logins};
use crate::{
    Calls as _, Provider,
    agents::{AUTO, Agent, DEFAULT},
    provider::AccountSignIn,
    shed_proto::{self, Account, AccountAdd, ExecParams},
};

const LOG_OUT: f64 = 30.0;

impl Logins {
    pub(super) fn record(&self, provider: &str) -> Option<&shed_proto::Provider> {
        let p: &Arc<dyn Provider> = self.provider(provider).ok()?;
        self.providers.record(&p.spec().agent)
    }

    /// Whether [`Logins::sign_out`] can sign `account` out.
    #[must_use]
    pub fn can_sign_out(&self, account: &Account) -> bool {
        let record = || self.record(&account.provider);
        account.name != DEFAULT || record().is_some_and(|r| r.logout.is_some())
    }

    /// The names of the `personas` that can't work without `account`: they name it, or it is the last one signed in of `all`.
    #[must_use]
    pub fn bots(&self, account: &Account, all: &[Account], personas: &[Agent]) -> Vec<String> {
        let works = |a: &Account| {
            matches!(
                AccountSignIn::of(a),
                AccountSignIn::Ready | AccountSignIn::Limited
            )
        };
        let other = |a: &Account| a.provider == account.provider && a.name != account.name;
        let last = !all.iter().any(|a| other(a) && works(a));
        let on = |p: &&Agent| {
            let provider = self.providers.for_agent(&p.agent);
            let provider = provider.map(|p| self.accounts_of(p.spec()));
            provider == Some(account.provider.as_str())
                && match p.account.as_deref().unwrap_or_default() {
                    "" | AUTO => last,
                    named => named == account.name,
                }
        };
        personas.iter().filter(on).map(|p| p.name.clone()).collect()
    }

    /// Signs `account` of provider `name` out. It stays in the list, so the owner can sign in to it again.
    pub fn sign_out(&self, name: &str, account: &str) -> Result<(), LoginError> {
        let p = self.provider(name)?;
        let provider = self.accounts_of(p.spec());
        if account == DEFAULT {
            return self.log_out(provider);
        }
        self.probe().account_rm(provider, account)?;
        let again = AccountAdd {
            provider: provider.to_owned(),
            name: account.to_owned(),
            ..AccountAdd::default()
        };
        if let Err(e) = self.shed.account_add(&again) {
            crate::note!("cooee: keeping {provider}/{account} in the list: {e}");
        }
        Ok(())
    }

    fn log_out(&self, provider: &str) -> Result<(), LoginError> {
        let record = self.record(provider);
        let label = label(provider);
        let Some((record, line)) = record.and_then(|r| Some((r, r.logout.as_ref()?))) else {
            let why = format!("Sign out of {label} on the Mini itself.");
            return Err(LoginError::Refused(why));
        };
        let keys = record.cache.iter().flat_map(|c| &c.api_vars);
        let unset = record
            .scrub
            .iter()
            .chain(keys)
            .chain(&record.config_dir_var);
        let mut cmd = vec!["env".to_owned()];
        cmd.extend(unset.flat_map(|v| ["-u".to_owned(), v.clone()]));
        cmd.extend(record.env.iter().map(|(k, v)| format!("{k}={v}")));
        cmd.extend(["sh", "-c", line].map(str::to_owned));
        self.shed.exec(&ExecParams {
            cmd,
            cwd: Some(PathBuf::from("/")),
            timeout: Some(LOG_OUT),
            ..ExecParams::default()
        })?;
        let now = self.probe().account_status(provider, DEFAULT)?;
        if AccountSignIn::of(&now) == AccountSignIn::SignedOut {
            return Ok(());
        }
        let why = format!("{label} is still signed in. Try again, or sign out on the Mini itself.");
        Err(LoginError::Refused(why))
    }
}
