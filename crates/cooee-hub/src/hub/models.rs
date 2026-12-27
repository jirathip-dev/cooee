use std::{collections::BTreeMap, fs, sync::Mutex};

use cooee_core::{
    Body, Calls as _, Change, Launch, agents, memory,
    models::{self, Offered},
    shed_proto::AcpSession,
};

use super::{Hub, HubError, Seed, lock, now};

const DAY: u64 = 24 * 60 * 60 * 1000;

pub(super) struct State {
    models: Mutex<Vec<cooee_core::models::Offered>>,
}

impl State {
    pub(super) fn open(seed: &Seed<'_>) -> Self {
        Self {
            models: Mutex::new(cooee_core::models::load(&seed.data.join("models.json"))),
        }
    }
}

impl Hub {
    /// Every agent and account's models, as last seen.
    #[must_use]
    pub fn models(&self) -> Vec<Offered> {
        lock(&self.areas.models.models).clone()
    }

    /// `agent`'s models on `account`: none until a session reported them.
    #[must_use]
    pub fn offered(&self, agent: &str, account: &str) -> Option<Offered> {
        let lists = lock(&self.areas.models.models);
        let mut found = lists.iter().filter(|o| o.agent == agent);
        found.find(|o| o.account == account).cloned()
    }

    pub(super) fn offers(&self, agent: &str, account: &str, pick: &str) -> Result<(), HubError> {
        match self.offered(agent, account) {
            Some(o) if !pick.is_empty() && o.resolve(pick).is_none() => Err(HubError::Refused(
                format!("{agent} offers no model {pick:?}"),
            )),
            _ => Ok(()),
        }
    }

    fn seen(&self, agent: &str, account: &str, models: &[[String; 2]]) {
        if models.is_empty() {
            return;
        }
        let mut lists = lock(&self.areas.models.models);
        lists.retain(|o| (o.agent.as_str(), o.account.as_str()) != (agent, account));
        lists.push(Offered {
            agent: agent.to_owned(),
            account: account.to_owned(),
            models: models.to_vec(),
            seen: now(),
        });
        if let Err(e) = models::save(&self.data.join("models.json"), &lists) {
            cooee_core::note!("cooee: models.json: {e}");
        }
    }

    fn remember_gone(&self, profile: &str, pick: &str, text: String) {
        let Ok(p) = agents::find(self.config_dir(), &self.data, profile) else {
            return;
        };
        if p.model != pick {
            return;
        }
        let e = memory::Edit {
            text: Some(text),
            ..memory::Edit::default()
        };
        let none = || std::io::Error::other("no config folder");
        let home = self.config_dir().ok_or_else(none);
        let kept = home.and_then(|c| agents::home(c, &p.id));
        if let Err(e) = kept.and_then(|h| memory::remember(&h, memory::By::Owner, &e, now())) {
            cooee_core::note!("cooee: persona {}: {e}", p.id);
        }
    }

    pub(super) fn settle(&self, id: &str, terminal: &str, s: &AcpSession) -> Result<(), HubError> {
        let live = self.live(id)?;
        let mut live = lock(&live);
        if !s.id.is_empty() && live.meta.session != s.id {
            s.id.clone_into(&mut live.meta.session);
            self.save(&live)?;
        }
        if live.chat.turn.apply_session(s) {
            let turn = live.chat.turn.clone();
            live.publish(self, vec![Change::State(turn)])?;
        }
        let meta = &live.meta;
        let (agent, account, pick) = (meta.agent.clone(), meta.account.clone(), meta.model.clone());
        self.seen(&agent, &account, &s.models);
        let Some(r) = self
            .offered(&agent, &account)
            .and_then(|o| o.resolve(&pick))
        else {
            return Ok(());
        };
        let mut gone = None;
        if let Some(short) = &r.fallback {
            let text = format!("model {pick} is gone: now {short} ({})", r.id);
            short.clone_into(&mut live.meta.model);
            self.save(&live)?;
            let item = live.chat.push(now(), 0, Body::Note { text: text.clone() });
            live.publish(self, vec![Change::Item(item)])?;
            gone = Some((live.meta.profile.clone(), text));
        }
        drop(live);
        if let Some((profile, text)) = gone {
            self.remember_gone(&profile, &pick, text);
        }
        if s.model.as_deref() != Some(r.id.as_str()) {
            self.shed.model(terminal, &r.id)?;
        }
        Ok(())
    }

    /// The agents and accounts whose models were last seen a day or more before `at`.
    #[must_use]
    pub fn stale(&self, at: u64) -> Vec<(String, String)> {
        let lists = lock(&self.areas.models.models);
        let old = lists.iter().filter(|o| at.saturating_sub(o.seen) >= DAY);
        old.map(|o| (o.agent.clone(), o.account.clone())).collect()
    }

    /// The daily refresh: starts `agent` on `account` (`launch`) only to keep the models its session reports.
    pub fn probe(&self, agent: &str, account: &str, launch: &Launch) -> Result<(), HubError> {
        let terminal = format!("cooee-models-{:x}", now());
        let dir = self.scratch.join("models");
        fs::create_dir_all(&dir).map_err(|e| super::refused(&dir, &e))?;
        let run = (agent, self.adapter(agent));
        let started = self
            .shed
            .run_acp(&terminal, (run.0, &run.1), &dir, &BTreeMap::new(), launch);
        let session = started.and_then(|_| self.shed.ready(&terminal, super::start::READY));
        self.discard(&terminal);
        self.seen(agent, account, &session?.models);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{setup::tests::opened, tests::until},
        *,
    };

    #[test]
    fn a_chat_stays_usable_while_the_note_of_a_gone_model_waits_for_its_bot() {
        let (dir, hub) = opened("model-gone");
        let config = dir.join("config");
        let toml = config.join("agents/ada/agent.toml");
        let mut text = fs::read_to_string(&toml).unwrap();
        text.push_str("model = \"claude-opus-3-20240229\"\n");
        fs::write(&toml, text).unwrap();
        "claude-opus-3-20240229".clone_into(&mut lock(&hub.live("t").unwrap()).meta.model);
        let new = "claude-opus-4-5-20251101".to_owned();
        let session = AcpSession {
            model: Some(new.clone()),
            models: vec![[new.clone(), new]],
            ..AcpSession::default()
        };
        let held = agents::hold(&config, "ada").unwrap();
        std::thread::scope(|s| {
            let settled = s.spawn(|| hub.settle("t", "cooee-t", &session));
            let live = hub.live("t").unwrap();
            until(|| {
                live.try_lock()
                    .is_ok_and(|l| l.meta.model != "claude-opus-3-20240229")
            });
            assert!(!settled.is_finished());
            drop(held);
            settled.join().unwrap().unwrap();
        });
        let notes = memory::notes(&agents::home(&config, "ada").unwrap());
        assert!(notes[0].text.contains("is gone: now"), "{notes:?}");
    }
}
