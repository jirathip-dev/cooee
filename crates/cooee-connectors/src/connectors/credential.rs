use super::{
    Auth, Clock, Connectors, EARLY, HttpsUrl,
    accounts::State,
    discover::{self, bearer},
    lock, text,
    tokens::{self, Credential, Kept, Refused, Secret},
};
use crate::mcp::Server;

type Bearing = ((String, String), u64);

pub(super) struct Sent {
    pub(super) headers: Vec<String>,
    pub(super) expires: u64,
    pub(super) sign_in: Option<String>,
}

pub(super) fn changed(server: &str) -> String {
    format!("{server}'s account or settings changed during this call: call it again")
}

pub(super) fn needs(connector: &str, account: &str) -> String {
    format!("{connector} ({account}) needs sign-in")
}

impl Connectors {
    pub(super) fn sign_in(&self, server: &str, account: &str) -> Result<Option<String>, String> {
        Ok(self.account(server, account)?.map(|a| a.sign_in))
    }

    pub(super) fn credential(
        &self,
        s: &Server,
        (account, sign_in): (&str, &str),
        now: Clock<'_>,
        again: Option<&Sent>,
    ) -> Result<Bearing, String> {
        let (url, way, auth) = discover::target(s)?;
        let item = tokens::item(&s.name, account);
        let needs = || needs(&s.name, account);
        let read = || {
            tokens::read(self.vault, &self.data, &item)
                .map_err(text)?
                .ok_or_else(needs)
        };
        let early = if again.is_none() { EARLY } else { 0 };
        let holds = |access: &Secret, expires: u64| {
            let (k, v) = bearer(access);
            let line = format!("{k}: {v}");
            expires > now().saturating_add(early)
                && !again.is_some_and(|sent| sent.headers.contains(&line))
        };
        let ready = |kept: &Kept| match (&kept.credential, &auth) {
            _ if kept.sign_in != sign_in => None,
            (Credential::Token { value }, Auth::Token { header, prefix, .. }) => {
                let value = format!("{prefix}{}", value.expose());
                Some(((header.clone(), value), u64::MAX))
            }
            (
                Credential::OAuth {
                    access, expires, ..
                },
                _,
            ) if holds(access, *expires) => Some((bearer(access), *expires)),
            _ => None,
        };
        let kept = read()?;
        if let Some(b) = ready(&kept).filter(|_| again.is_none()) {
            return Ok(b);
        }
        let _one = lock(&self.refreshing);
        if self.sign_in(&s.name, account)?.as_deref() != Some(sign_in) {
            return Err(changed(&s.name));
        }
        let kept = read()?;
        if let Some(b) = ready(&kept) {
            return Ok(b);
        }
        let old = match kept.credential {
            Credential::OAuth {
                refresh: Some(old), ..
            } if kept.sign_in == sign_in => old,
            _ => return Err(needs()),
        };
        let a = self.account(&s.name, account)?.ok_or_else(needs)?;
        let issuer = HttpsUrl::try_from(a.issuer.clone())?;
        let token = discover::endpoints(&*self.net, &issuer)?.token;
        let fresh = tokens::refresh(
            (&*self.net, &token),
            &self.client_for(&a)?,
            (old, way.resource(&url)),
            now(),
        );
        self.refreshed(fresh, (&s.name, account), (&item, sign_in))
    }

    fn refreshed(
        &self,
        fresh: Result<Credential, Refused>,
        (connector, account): (&str, &str),
        item: (&str, &str),
    ) -> Result<Bearing, String> {
        let needs = || needs(connector, account);
        match fresh {
            Ok(c) => {
                self.account(connector, account)?.ok_or_else(needs)?;
                tokens::keep(self.vault, &self.data, item, &c).map_err(text)?;
                self.mark((connector, account), &State::SignedIn)?;
                match c {
                    Credential::OAuth {
                        access, expires, ..
                    } => Ok((bearer(&access), expires)),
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

    /// Signs account `account` of `connector` out: its keychain item and row go, and the service is asked to revoke cooee's access when it can be.
    pub fn signout(&self, connector: &str, account: &str) -> Result<String, String> {
        let _one = lock(&self.refreshing);
        let item = tokens::item(connector, account);
        let kept = tokens::read(self.vault, &self.data, &item).map_err(text)?;
        let row = self.account(connector, account)?;
        if kept.is_none() && row.is_none() {
            return Ok(format!("{connector} ({account}) isn't signed in."));
        }
        let revoked = match (kept.as_ref().map(|k| (&k.sign_in, &k.credential)), &row) {
            (Some((from, c @ Credential::OAuth { .. })), Some(a)) if *from == a.sign_in => {
                HttpsUrl::try_from(a.issuer.clone())
                    .and_then(|i| discover::endpoints(&*self.net, &i))
                    .ok()
                    .and_then(|e| e.revoke)
                    .is_some_and(|at| {
                        self.client_for(a)
                            .is_ok_and(|cl| tokens::revoke((&*self.net, &at), &cl, c).is_ok())
                    })
            }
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
