use std::{fs, io};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    Auth, Connectors, HttpsUrl, discover, lock, text,
    tokens::{self, Client, Secret},
};
use crate::mcp::Server;

#[derive(Serialize, Deserialize)]
pub(super) struct File {
    pub(super) format: u32,
    pub(super) clients: Vec<Registration>,
    pub(super) accounts: Vec<Account>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Registration {
    pub(super) issuer: String,
    pub(super) redirect: String,
    pub(super) client_id: String,
    pub(super) has_secret: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Account {
    pub(super) connector: String,
    pub(super) name: String,
    #[serde(flatten)]
    pub(super) state: State,
    pub(super) issuer: String,
    pub(super) client: String,
    pub(super) scopes: Vec<String>,
    pub(super) since: u64,
    #[serde(default)]
    pub(super) sign_in: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(super) enum State {
    SignedIn,
    NeedsSignIn { why: String },
}

impl Connectors {
    pub(super) fn load(&self) -> Result<File, String> {
        match fs::read(self.data.join("connectors.json")) {
            Ok(b) => serde_json::from_slice(&b).map_err(text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(File {
                format: 1,
                clients: Vec::new(),
                accounts: Vec::new(),
            }),
            Err(e) => Err(text(e)),
        }
    }

    pub(super) fn change<T>(&self, f: impl FnOnce(&mut File) -> T) -> Result<T, String> {
        let _held = lock(&self.file);
        let mut file = self.load()?;
        let done = f(&mut file);
        let bytes = serde_json::to_vec_pretty(&file).map_err(text)?;
        crate::write_private(&self.data.join("connectors.json"), &bytes).map_err(text)?;
        Ok(done)
    }

    pub(super) fn client_of(&self, r: &Registration) -> Result<Client, String> {
        let secret = if r.has_secret {
            let name = tokens::client_item(&r.issuer, &r.redirect);
            (self.vault.get)(&self.data, &name).map_err(text)?
        } else {
            None
        };
        Ok(Client {
            id: r.client_id.clone(),
            secret: secret.map(Secret::new),
        })
    }

    pub(super) fn registered(
        &self,
        issuer: &str,
        redirect: &str,
    ) -> Result<Option<Registration>, String> {
        let file = self.load()?;
        Ok(file
            .clients
            .into_iter()
            .find(|r| r.issuer == issuer && (r.redirect == redirect || r.redirect.is_empty())))
    }

    fn save_client(&self, r: Registration, secret: Option<&str>) -> Result<Registration, String> {
        if let Some(s) = secret {
            let name = tokens::client_item(&r.issuer, &r.redirect);
            (self.vault.set)(&self.data, &name, s).map_err(text)?;
        }
        let kept = r.clone();
        self.change(move |f| {
            f.clients
                .retain(|o| (&o.issuer, &o.redirect) != (&r.issuer, &r.redirect));
            f.clients.push(r);
        })?;
        Ok(kept)
    }

    pub(super) fn register(
        &self,
        url: &HttpsUrl,
        issuer: &str,
        redirect: &str,
    ) -> Result<Registration, String> {
        let body = json!({
            "client_name": "cooee",
            "redirect_uris": [redirect],
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
        });
        let headers = ["Content-Type: application/json".to_owned()];
        let body = body.to_string();
        let r = self
            .net
            .fetch("POST", url.as_str(), &headers, Some(body.as_bytes()))?;
        let doc = r.json();
        let id = doc
            .get("client_id")
            .and_then(Value::as_str)
            .filter(|_| r.ok());
        let id = id.ok_or_else(|| {
            format!(
                "the sign-in server refused cooee's registration ({})",
                r.status
            )
        })?;
        let secret = doc.get("client_secret").and_then(Value::as_str);
        let reg = Registration {
            issuer: issuer.to_owned(),
            redirect: redirect.to_owned(),
            client_id: id.to_owned(),
            has_secret: secret.is_some(),
        };
        self.save_client(reg, secret)
    }

    /// Saves the owner's sign-in client `id` (and `secret`) for `s`'s sign-in server: its sentence.
    pub fn add_client(&self, s: &Server, id: &str, secret: Option<&str>) -> Result<String, String> {
        let (url, way, auth) = discover::target(s)?;
        let Auth::OAuth { issuer, .. } = auth else {
            return Err(format!("{} doesn't sign in with OAuth", s.name));
        };
        if id.is_empty() || id.contains(char::is_control) {
            return Err("a client id is one line".to_owned());
        }
        let (issuer, _) = discover::discover(&*self.net, (&url, way), issuer.as_ref())?;
        let reg = Registration {
            issuer: issuer.as_str().to_owned(),
            redirect: String::new(),
            client_id: id.to_owned(),
            has_secret: secret.is_some(),
        };
        self.save_client(reg, secret)?;
        Ok(format!("Saved the client for {}.", issuer.as_str()))
    }

    pub(super) fn account(&self, connector: &str, name: &str) -> Result<Option<Account>, String> {
        Ok(self
            .load()?
            .accounts
            .into_iter()
            .find(|a| a.connector == connector && a.name == name))
    }

    pub(super) fn client_for(&self, a: &Account) -> Result<Client, String> {
        let file = self.load()?;
        let r = file
            .clients
            .iter()
            .find(|r| r.issuer == a.issuer && r.client_id == a.client);
        self.client_of(r.ok_or("its sign-in client is gone: sign in again")?)
    }
}
