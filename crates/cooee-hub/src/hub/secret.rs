pub use cooee_core::api::SecretAsk;
use cooee_core::{Calls as _, mcp, secrets};

use super::{
    Hub, HubError, LABEL,
    away::{said, typed_into},
    proposals::Proposed,
};

pub(super) struct Asked {
    name: String,
    terminal: String,
    key: Option<String>,
    persona: String,
    saved: bool,
}

fn entered(name: &str) -> String {
    format!("secret {name} entered")
}

impl Hub {
    /// An agent's `secret` in thread `id`: a saved one (its persona's, else a shared one) is typed into the terminal at once once the persona used it, its first use asks the owner (#1043).
    pub fn secret(&self, id: &str, token: &str, mut a: SecretAsk) -> Result<String, HubError> {
        let me = self.token_of(id, token)?;
        if !mcp::var(&a.name) {
            return Err(HubError::Refused(
                "name the secret like a variable: CRUNCHBASE_KEY".to_owned(),
            ));
        }
        a.terminal = typed_into(&me, a.terminal)?;
        let persona = me.profile;
        if a.save && persona.is_empty() {
            return Err(HubError::Refused(
                "only a persona's thread can save a secret".to_owned(),
            ));
        }
        let t = self.shed.get(&a.terminal).map_err(|e| said(e.into()))?;
        if t.acp.is_some() || t.labels.contains_key(&format!("{LABEL}.owner")) {
            return Err(HubError::Refused(format!(
                "{} is an agent's session or the owner's shell: cooee types a secret only into a program's terminal",
                a.terminal
            )));
        }
        if let Some(code) = (a.name == cooee_core::mail::CODE)
            .then(|| self.mail_code(&persona))
            .flatten()
        {
            self.enter(&a.terminal, &code)?;
            return Ok(entered(&a.name));
        }
        let key = secrets::persona(&persona, &a.name);
        if let Some(saved) = self.saved_key(&persona, &key, &a.name)? {
            return self.use_saved(id, &persona, saved, a);
        }
        let why: String = a.why.trim().chars().take(300).collect();
        let kept = if a.save {
            format!("saved in the keychain for {persona}")
        } else {
            "typed once, never stored".to_owned()
        };
        let tool = format!("secret {} for {}: {why} · {kept}", a.name, a.terminal);
        let said = format!(
            "Asked the owner for secret {0}. Once they drop it, cooee types it into {1} and tells you `{2}`; you never see the value.",
            a.name,
            a.terminal,
            entered(&a.name)
        );
        let asked = Asked {
            name: a.name.clone(),
            terminal: a.terminal,
            key: a.save.then_some(key),
            persona,
            saved: false,
        };
        self.raise(id, (tool, "secret", a.name), Proposed::Secret(asked))?;
        Ok(said)
    }

    fn enter(&self, terminal: &str, value: &str) -> Result<(), HubError> {
        let typed = self.shed.type_line(terminal, value);
        typed.map_err(|e| said(e.into()))
    }

    fn saved_key(&self, persona: &str, key: &str, name: &str) -> Result<Option<String>, HubError> {
        let refused = |e: std::io::Error| HubError::Refused(e.to_string());
        if persona.is_empty() {
            return Ok(None);
        }
        if secrets::get(&self.data, key).map_err(refused)?.is_some() {
            return Ok(Some(key.to_owned()));
        }
        Ok(secrets::get(&self.data, name)
            .map_err(refused)?
            .map(|_| name.to_owned()))
    }

    fn use_saved(
        &self,
        id: &str,
        persona: &str,
        key: String,
        a: SecretAsk,
    ) -> Result<String, HubError> {
        if secrets::known(&self.data, &key, persona) {
            let v = secrets::get(&self.data, &key)
                .map_err(|e| HubError::Refused(e.to_string()))?
                .ok_or_else(|| HubError::Refused(format!("secret {} is gone", a.name)))?;
            self.enter(&a.terminal, &v)?;
            secrets::used(&self.data, &key, persona).ok();
            return Ok(entered(&a.name));
        }
        let why: String = a.why.trim().chars().take(300).collect();
        let tool = format!(
            "{persona} wants saved secret {} for {}: {why} · its first use, then without asking",
            a.name, a.terminal
        );
        let said = format!(
            "Asked the owner to let you use saved secret {0} the first time. Once they approve, cooee types it into {1} and tells you `{2}`; you never see the value.",
            a.name,
            a.terminal,
            entered(&a.name)
        );
        let asked = Asked {
            name: a.name.clone(),
            terminal: a.terminal,
            key: Some(key),
            persona: persona.to_owned(),
            saved: true,
        };
        let card = (tool, "routine", format!("secret {}", a.name));
        self.raise(id, card, Proposed::Secret(asked))?;
        Ok(said)
    }

    pub(super) fn drop_secret(
        &self,
        (id, item): (&str, u64),
        a: &Asked,
        value: Option<&str>,
    ) -> Result<String, String> {
        let v = match (&a.key, a.saved) {
            (Some(key), true) => secrets::get(&self.data, key)
                .map_err(|e| e.to_string())?
                .ok_or(format!("secret {} is gone", a.name))?,
            _ => value
                .filter(|v| !v.is_empty())
                .ok_or("no value was sent")?
                .to_owned(),
        };
        if v.contains(['\n', '\r']) {
            return Err("a secret is one line".to_owned());
        }
        if let Some(key) = &a.key {
            if !a.saved {
                secrets::set(&self.data, key, &v).map_err(|e| e.to_string())?;
            }
            secrets::used(&self.data, key, &a.persona).map_err(|e| e.to_string())?;
        }
        self.enter(&a.terminal, &v).map_err(|e| e.to_string())?;
        let said = entered(&a.name);
        self.queue(id, &said, &format!("secret-{item}"), &[], None)
            .ok();
        Ok(said)
    }
}
