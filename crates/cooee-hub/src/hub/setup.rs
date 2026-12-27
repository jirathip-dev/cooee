pub use cooee_core::api::PersonaUpdate as Update;
use cooee_core::{
    Body, Change,
    agents::{self, Agent, Home},
    chief,
};

use super::{Hub, HubError, lock, now, proposals::Proposed};

pub(super) struct Edit {
    pub(super) home: Home,
    new: Agent,
    changed: Vec<&'static str>,
}

fn apply(u: &Update, mut p: Agent) -> (Agent, Vec<&'static str>) {
    let mut changed = Vec::new();
    for (name, new, old) in [
        ("Character", &u.character, &mut p.character),
        ("Instructions", &u.instructions, &mut p.instructions),
    ] {
        if let Some(new) = new.as_ref().filter(|n| *n != old) {
            new.clone_into(old);
            changed.push(name);
        }
    }
    (p, changed)
}

fn diff(old: &Agent, new: &Agent) -> String {
    let mut out = Vec::new();
    for (name, was, now) in [
        ("Character", &old.character, &new.character),
        ("Instructions", &old.instructions, &new.instructions),
    ] {
        if was != now {
            out.push(name.to_owned());
            out.extend(was.lines().map(|l| format!("-{l}")));
            out.extend(now.lines().map(|l| format!("+{l}")));
        }
    }
    out.join("\n")
}

impl Hub {
    fn save_edit(&self, e: Edit) -> Result<Vec<&'static str>, String> {
        let config = self
            .config_dir()
            .ok_or("there is no config folder for personas")?;
        chief::save_carded(config, &self.data, &e.home, e.new).map_err(|e| e.to_string())?;
        Ok(e.changed)
    }

    /// An agent's `update_persona` in thread `id`: a setup chat's is saved at once, with an `Updated …` line each; any other's is a card with the diff, saved only when the owner approves it.
    pub fn update_persona(&self, id: &str, token: &str, u: &Update) -> Result<String, HubError> {
        let meta = self.token_of(id, token)?;
        self.scan(
            id,
            "update its persona",
            u.character.iter().chain(&u.instructions),
        )?;
        let none = || HubError::Refused(format!("thread {id} has no persona"));
        let home = self
            .config_dir()
            .and_then(|c| agents::home(c, &meta.profile).ok())
            .ok_or_else(none)?;
        let old = agents::find(self.config_dir(), &self.data, &meta.profile).map_err(|_| none())?;
        let (new, changed) = apply(u, old.clone());
        if changed.is_empty() {
            return Err(HubError::Refused(
                "give a new character or instructions".to_owned(),
            ));
        }
        if meta.setup {
            let live = self.live(id)?;
            let edit = Edit { home, new, changed };
            let changed = self.save_edit(edit).map_err(HubError::Refused)?;
            let mut live = lock(&live);
            let items = changed.iter().map(|f| {
                let text = format!("Updated {f}");
                Change::Item(live.chat.push(now(), 0, Body::Note { text }))
            });
            let items = items.collect();
            live.publish(self, items)?;
            return Ok("Saved; it reaches your next session.".to_owned());
        }
        let tool = format!("update {}'s {}", old.name, changed.join(" and "));
        let card = (tool, "persona", diff(&old, &new));
        let options = [("approve", "approve"), ("deny", "deny")];
        let edit = Box::new(Edit { home, new, changed });
        self.raise_with(id, card, &options, Proposed::Persona(edit))?;
        Ok(
            "Asked. The owner sees a card with the diff; nothing is saved unless they approve it."
                .to_owned(),
        )
    }

    pub(super) fn persona_answer(
        &self,
        id: &str,
        item: u64,
        option: &str,
    ) -> Result<Option<String>, String> {
        let edit = match self.proposal(id, item) {
            Some(Proposed::Persona(edit)) => Some(*edit),
            _ => None,
        };
        if option != "approve" {
            return Ok(Some("denied".to_owned()));
        }
        let edit = edit.ok_or("this update ran out (cooee restarted): ask the agent again")?;
        let changed = self.save_edit(edit)?;
        Ok(Some(format!("updated {}", changed.join(" and "))))
    }
}

#[cfg(test)]
pub(super) mod tests;
