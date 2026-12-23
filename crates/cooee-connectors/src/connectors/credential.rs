use super::{
    Auth, Connectors, EARLY, HttpsUrl,
    accounts::State,
    discover::{self, bearer},
    lock, text,
    tokens::{self, Credential, Refused},
};
use crate::mcp::Server;

impl Connectors {
    /// The header account `account` of `s` calls with now: its token, or its OAuth access refreshed a minute
    /// before it expires (one refresh at a time).
    pub(crate) fn credential(
        &self,
        s: &Server,
        account: &str,
        now: u64,
    ) -> Result<(String, String), String> {
        let (url, way, auth) = discover::target(s)?;
        let item = tokens::item(&s.name, account);
        let needs = || format!("{} ({account}) needs sign-in", s.name);
        let read = || {
            tokens::read(self.vault, &self.data, &item)
                .map_err(text)?
                .ok_or_else(needs)
        };
        match (read()?, auth) {
            (Credential::Token { value }, Auth::Token { header, prefix, .. }) => {
                return Ok((header, format!("{prefix}{}", value.expose())));
            }
            (
                Credential::OAuth {
                    access, expires, ..
                },
                _,
            ) if expires > now.saturating_add(EARLY) => {
                return Ok(bearer(&access));
            }
            (Credential::OAuth { .. }, _) => {}
            _ => return Err(needs()),
        }
        let _one = lock(&self.refreshing);
        let old = match read()? {
            Credential::OAuth {
                access, expires, ..
            } if expires > now.saturating_add(EARLY) => return Ok(bearer(&access)),
            Credential::OAuth {
                refresh: Some(old), ..
            } => old,
            _ => return Err(needs()),
        };
        let a = self.account(&s.name, account)?.ok_or_else(needs)?;
        let issuer = HttpsUrl::try_from(a.issuer.clone())?;
        let token = discover::endpoints(&*self.net, &issuer)?.token;
        let fresh = tokens::refresh(
            (&*self.net, &token),
            &self.client_for(&a)?,
            (old, way.resource(&url)),
            now,
        );
        self.refreshed(fresh, (&s.name, account), &item)
    }

    fn refreshed(
        &self,
        fresh: Result<Credential, Refused>,
        (connector, account): (&str, &str),
        item: &str,
    ) -> Result<(String, String), String> {
        let needs = || format!("{connector} ({account}) needs sign-in");
        match fresh {
            Ok(c) => {
                tokens::keep(self.vault, &self.data, item, &c).map_err(text)?;
                self.mark((connector, account), &State::SignedIn)?;
                match c {
                    Credential::OAuth { access, .. } => Ok(bearer(&access)),
                    Credential::Token { .. } => Err(needs()),
                }
            }
            Err(Refused::Service(why)) => {
                let state = State::NeedsSignIn { why: why.clone() };
                self.mark((connector, account), &state)?;
                Err(format!("{}: {why}", needs()))
            }
            Err(Refused::Net(e)) => Err(e),
        }
    }

    /// Sets account `account` of `connector`'s row to `state`; a transient failure (a network error, a 429 or a 5xx)
    /// never comes here, so it leaves the row as it was.
    fn mark(&self, (connector, account): (&str, &str), state: &State) -> Result<(), String> {
        self.change(|f| {
            for a in f
                .accounts
                .iter_mut()
                .filter(|a| a.connector == connector && a.name == account)
            {
                a.state = state.clone();
            }
        })
    }

    /// Signs account `account` of `connector` out: its keychain item and row go, and the service is asked to
    /// revoke cooee's access when it can be.
    pub fn signout(&self, connector: &str, account: &str) -> Result<String, String> {
        let item = tokens::item(connector, account);
        let cred = tokens::read(self.vault, &self.data, &item).map_err(text)?;
        let row = self.account(connector, account)?;
        if cred.is_none() && row.is_none() {
            return Ok(format!("{connector} ({account}) isn't signed in."));
        }
        let revoked = match (&cred, &row) {
            (Some(c @ Credential::OAuth { .. }), Some(a)) => HttpsUrl::try_from(a.issuer.clone())
                .and_then(|i| discover::endpoints(&*self.net, &i))
                .ok()
                .and_then(|e| e.revoke)
                .is_some_and(|at| {
                    self.client_for(a)
                        .is_ok_and(|cl| tokens::revoke((&*self.net, &at), &cl, c).is_ok())
                }),
            _ => false,
        };
        (self.vault.remove)(&self.data, &item).map_err(text)?;
        self.change(|f| {
            f.accounts
                .retain(|a| !(a.connector == connector && a.name == account));
        })?;
        Ok(if revoked {
            format!("Signed {connector} ({account}) out; the service revoked cooee's access.")
        } else {
            format!(
                "Signed {connector} ({account}) out. The service wasn't told: remove cooee in its own settings too."
            )
        })
    }

    /// Signs every account of `connector` out (it is being removed).
    pub fn forget(&self, connector: &str) -> Result<(), String> {
        let names: Vec<String> = self
            .load()?
            .accounts
            .into_iter()
            .filter(|a| a.connector == connector)
            .map(|a| a.name)
            .collect();
        for n in names {
            self.signout(connector, &n)?;
        }
        Ok(())
    }
}
