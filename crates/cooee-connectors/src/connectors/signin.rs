use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};

use super::{
    Auth, Client as Kind, Connectors, HttpsUrl, Name, TEN_MINUTES,
    accounts::{Account, Registration, State},
    discover::{self, authorize_link, redirect},
    lock, text,
    tokens::{self, Credential, Refused, Secret},
};
use crate::{
    api::{FlowState, SignInStart},
    mcp::Server,
};

struct Started {
    state: Secret,
    verifier: Secret,
    redirect: String,
    issuer: String,
    token: HttpsUrl,
    client: Registration,
    resource: String,
    scopes: Vec<String>,
}

enum Pending {
    OAuth(Box<Started>),
    Token,
    Taken,
}

pub(super) struct Flow {
    id: String,
    connector: String,
    account: String,
    made: u64,
    ended: Option<Result<(), String>>,
    pending: Pending,
}

fn said(r: Refused) -> String {
    match r {
        Refused::Service(s) | Refused::Net(s) => s,
    }
}

fn random(n: usize) -> Result<String, String> {
    crate::random(n).map(|b| B64.encode(b)).map_err(text)
}

impl Connectors {
    fn start(&self, flow: Flow, now: u64) {
        let mut flows = lock(&self.flows);
        flows.retain(|f| now.saturating_sub(f.made) <= 2 * TEN_MINUTES);
        flows.push(flow);
    }

    fn sign_in_client(
        &self,
        s: &Server,
        issuer: &HttpsUrl,
        (redirect, kind, register): (&str, Kind, Option<&HttpsUrl>),
    ) -> Result<Registration, String> {
        match (self.registered(issuer.as_str(), redirect)?, kind, register) {
            (Some(r), ..) => Ok(r),
            (None, Kind::Registered, Some(at)) => self.register(at, issuer.as_str(), redirect),
            _ => Err(format!(
                "{} needs a sign-in client made once on the service: add it under connectors › {}",
                issuer.as_str(),
                s.name
            )),
        }
    }

    /// Starts signing account `account` of `s` in, reached at `origin` (`host`): a token flow's help, or the URL the owner opens; the flow's id either way.
    pub fn signin(
        &self,
        s: &Server,
        account: &str,
        (origin, host): (&str, &str),
        now: u64,
    ) -> Result<SignInStart, String> {
        let account = Name::try_from(account)?.as_str().to_owned();
        let (url, way, auth) = discover::target(s)?;
        let id = random(16)?;
        let flow = |pending| Flow {
            id: id.clone(),
            connector: s.name.clone(),
            account: account.clone(),
            made: now,
            ended: None,
            pending,
        };
        let (issuer, scopes, kind) = match auth {
            Auth::None => return Err(format!("{} needs no sign-in", s.name)),
            Auth::Token { help, .. } => {
                self.start(flow(Pending::Token), now);
                return Ok(SignInStart {
                    flow: id,
                    help: Some(help),
                    ..SignInStart::default()
                });
            }
            Auth::OAuth {
                issuer,
                scopes,
                client,
            } => (issuer, scopes, client),
        };
        let redirect = redirect(origin, host)?;
        let (issuer, ends) = discover::discover(&*self.net, (&url, way), issuer.as_ref())?;
        let client = self.sign_in_client(s, &issuer, (&redirect, kind, ends.register.as_ref()))?;
        let (verifier, challenge) = super::pkce(&crate::random(32).map_err(text)?);
        let state = random(24)?;
        let resource = way.resource(&url).to_owned();
        let open = authorize_link(
            (&ends.authorize, way),
            (&client.client_id, &redirect),
            (&state, &challenge),
            (&scopes, &resource),
        );
        let started = Started {
            state: Secret::new(state),
            verifier: Secret::new(verifier),
            redirect,
            issuer: issuer.as_str().to_owned(),
            token: ends.token,
            client,
            resource,
            scopes,
        };
        self.start(flow(Pending::OAuth(Box::new(started))), now);
        Ok(SignInStart {
            flow: id,
            help: None,
            open: Some(open),
            until: Some("cooee".to_owned()),
        })
    }

    fn signed_in(
        &self,
        (connector, account): (&str, &str),
        c: &Credential,
        (issuer, client, scopes): (&str, &str, Vec<String>),
        now: u64,
    ) -> Result<(), String> {
        let sign_in = random(16)?;
        let _one = lock(&self.refreshing);
        let item = tokens::item(connector, account);
        let before = (self.vault.get)(&self.data, &item).map_err(text)?;
        tokens::keep(self.vault, &self.data, (&item, &sign_in), c).map_err(text)?;
        let row = Account {
            connector: connector.to_owned(),
            name: account.to_owned(),
            state: State::SignedIn,
            issuer: issuer.to_owned(),
            client: client.to_owned(),
            scopes,
            since: now,
            sign_in,
        };
        self.change(|f| {
            f.accounts
                .retain(|a| (a.connector.as_str(), a.name.as_str()) != (connector, account));
            f.accounts.push(row);
        })
        .map_err(|e| {
            let back = match before {
                Some(line) => (self.vault.set)(&self.data, &item, &line),
                None => (self.vault.remove)(&self.data, &item),
            };
            match back {
                Ok(()) => e,
                Err(b) => format!("{e}; the token before it is lost: {b}"),
            }
        })
    }

    /// The owner's pasted token `value` for token flow `flow` of `connector`: kept in the keychain, once.
    pub fn paste(
        &self,
        connector: &str,
        flow: &str,
        value: &str,
        now: u64,
    ) -> Result<String, String> {
        if value.trim().is_empty() || value.contains(char::is_control) {
            return Err("a token is one line".to_owned());
        }
        let account = {
            let mut flows = lock(&self.flows);
            let f = flows.iter_mut().find(|f| {
                f.id == flow
                    && f.connector == connector
                    && f.ended.is_none()
                    && matches!(f.pending, Pending::Token)
            });
            let f = f.filter(|f| now.saturating_sub(f.made) <= TEN_MINUTES);
            let f = f.ok_or("no such sign-in in the last 10 minutes: start it again")?;
            f.ended = Some(Ok(()));
            f.account.clone()
        };
        let c = Credential::Token {
            value: Secret::new(value.trim().to_owned()),
        };
        let done = self.signed_in((connector, &account), &c, ("", "", Vec::new()), now);
        if let Err(e) = &done {
            self.end(flow, Err(e.clone()));
        }
        done.map(|()| "Saved in the Mac's keychain.".to_owned())
    }

    fn end(&self, id: &str, how: Result<(), String>) {
        if let Some(f) = lock(&self.flows).iter_mut().find(|f| f.id == id) {
            f.ended = Some(how);
        }
    }

    /// Sign-in `id`'s state: `waiting` (also while its code is exchanged), `signed_in` or `failed` (and why).
    #[must_use]
    pub fn flow(&self, id: &str, now: u64) -> Option<FlowState> {
        let flows = lock(&self.flows);
        let f = flows.iter().find(|f| f.id == id)?;
        let (state, why) = match &f.ended {
            Some(Ok(())) => ("signed_in", None),
            Some(Err(why)) => ("failed", Some(why.as_str())),
            None if matches!(f.pending, Pending::Taken) => ("waiting", None),
            None if now.saturating_sub(f.made) > TEN_MINUTES => {
                ("failed", Some("the sign-in took over 10 minutes"))
            }
            None => ("waiting", None),
        };
        Some(FlowState {
            state: state.to_owned(),
            connector: f.connector.clone(),
            account: f.account.clone(),
            why: why.map(str::to_owned),
        })
    }

    #[cfg(test)]
    pub(super) fn taken(&self, state: &str, now: u64) -> Option<String> {
        self.take(state, now).map(|(id, ..)| id)
    }

    fn take(&self, state: &str, now: u64) -> Option<(String, String, String, Box<Started>)> {
        let mut flows = lock(&self.flows);
        let f = flows.iter_mut().find(|f| {
            f.ended.is_none()
                && matches!(&f.pending, Pending::OAuth(s) if s.state.expose() == state)
        })?;
        if now.saturating_sub(f.made) > TEN_MINUTES {
            f.ended = Some(Err("the sign-in took over 10 minutes".to_owned()));
            return None;
        }
        let Pending::OAuth(started) = std::mem::replace(&mut f.pending, Pending::Taken) else {
            return None;
        };
        Some((
            f.id.clone(),
            f.connector.clone(),
            f.account.clone(),
            started,
        ))
    }

    /// The sign-in server's redirect back with `state` and its code (or its error): the flow it ends, when one waits for that state; a stale or used state ends nothing.
    pub fn callback(&self, state: &str, outcome: Result<&str, &str>, now: u64) -> Option<String> {
        let (id, connector, account, started) = self.take(state, now)?;
        let Started {
            verifier,
            redirect,
            issuer,
            token,
            client,
            resource,
            scopes,
            ..
        } = *started;
        let done = outcome
            .map_err(|e| format!("the service said: {e}"))
            .and_then(|code| {
                let c = self.client_of(&client)?;
                let got = (code, &verifier, redirect.as_str(), resource.as_str());
                let cred = tokens::exchange((&*self.net, &token), &c, got, now).map_err(said)?;
                self.signed_in(
                    (&connector, &account),
                    &cred,
                    (&issuer, &client.client_id, scopes),
                    now,
                )
            });
        self.end(&id, done);
        Some(id)
    }
}
