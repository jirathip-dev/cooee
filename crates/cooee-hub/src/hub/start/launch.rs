use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{Arc, Mutex},
};

use cooee_core::{Body, Change, Chat, Queued, Thread, provider::Gap};

use super::*;
use crate::hub::{Hub, HubError, LABEL, live::Live, lock, now, refused};

impl Hub {
    pub(in crate::hub) fn admit(
        &self,
        agent: &str,
        folder: &Path,
        text: &str,
        random_id: &str,
        recipe: &Recipe,
    ) -> Result<(String, bool), HubError> {
        if text.trim().is_empty() {
            return Err(HubError::Refused("the first message is empty".to_owned()));
        }
        self.offers(agent, &recipe.account, &recipe.model)?;
        let title = opening(text);
        let (id, fresh) = self.mint(random_id, |id| Thread {
            terminal: format!("cooee-{id}"),
            id,
            title,
            agent: agent.to_owned(),
            folder: Some(folder.to_owned()).filter(|f| !f.as_os_str().is_empty()),
            account: recipe.account.clone(),
            profile: recipe.profile.clone(),
            model: recipe.model.clone(),
            effort: recipe.effort.clone(),
            random_id: random_id.to_owned(),
            room: recipe.room.clone(),
            asked_by: recipe.asked_by.clone(),
            handed_by: recipe.handed_by.clone(),
            setup: recipe.setup,
            routine: recipe.routine.clone(),
            ..Thread::default()
        })?;
        if fresh && recipe.gaps.contains(&Gap::PersonalFiles) {
            let live = self.live(&id)?;
            let mut live = lock(&live);
            let text = Gap::PersonalFiles.words();
            let item = live.chat.push(now(), 0, Body::Note { text });
            live.publish(self, vec![Change::Item(item)])?;
        }
        Ok((id, fresh))
    }

    pub(in crate::hub) fn mint(
        &self,
        random_id: &str,
        make: impl FnOnce(String) -> Thread,
    ) -> Result<(String, bool), HubError> {
        let mut last = lock(&self.last);
        let started = self.all().into_iter().find_map(|l| {
            let l = lock(&l);
            let same = !random_id.is_empty() && l.meta.random_id == random_id;
            same.then(|| l.meta.id.clone())
        });
        if let Some(id) = started {
            return Ok((id, false));
        }
        *last = (*last + 1).max(now());
        while lock(&self.threads).contains_key(&format!("t{:x}", *last)) {
            *last += 1;
        }
        let id = format!("t{:x}", *last);
        let meta = make(id.clone());
        self.store.save(&meta)?;
        let terminal = meta.terminal.clone();
        let live = Arc::new(Mutex::new(Live::new(meta, Chat::default())));
        self.insert(id.clone(), terminal, &live);
        Ok((id, true))
    }

    pub(in crate::hub) fn connect(
        &self,
        id: &str,
        (fresh, keep): (bool, bool),
        first: Queued,
        recipe: &Recipe,
    ) -> Result<(), HubError> {
        let live = self.live(id)?;
        let (terminal, agent, folder) = {
            let l = lock(&live);
            let folder = l.meta.folder.clone();
            (l.meta.terminal.clone(), l.meta.agent.clone(), folder)
        };
        let folder = if let Some(f) = folder {
            f
        } else {
            let dir = self.scratch.join(id);
            fs::create_dir_all(&dir).map_err(|e| refused(&dir, &e))?;
            dir
        };
        if fresh || (keep && self.shed.get(&terminal).is_err()) {
            let room = Some(&recipe.room).filter(|r| !r.is_empty());
            let mut labels = BTreeMap::from([
                (LABEL.to_owned(), "1".to_owned()),
                (format!("{LABEL}.thread"), room.map_or(id, |r| r).to_owned()),
            ]);
            if room.is_some() {
                labels.insert(format!("{LABEL}.member"), recipe.profile.clone());
            }
            let mut launch = self.mcp_launch(id, recipe)?;
            for (_, v) in &mut launch.env {
                *v = v.replace("{thread}", id);
            }
            if let Err(e) = self.shed.run_acp(
                &terminal,
                (&agent, &self.adapter(&agent)),
                &folder,
                &labels,
                &launch,
            ) && self.shed.get(&terminal).is_err()
            {
                if !keep {
                    self.remove(id);
                    self.store.remove(id)?;
                }
                return Err(e.into());
            }
            let mut l = lock(&live);
            l.meta.skills.clone_from(&recipe.skills);
            self.save(&l)?;
        }
        let session = self.ready_unless_exited(&agent, &terminal)?;
        if let Err(e) = self.settle(id, &terminal, &session) {
            cooee_core::note!("cooee: {id}: model: {e}");
        }
        let note = self.unconnected(recipe)?;
        let before = [recipe.instructions.trim_end(), &note].map(str::trim);
        let before = before
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        let random_id = first.random_id.clone();
        self.send_made(id, &random_id, &before.join("\n\n"), |l| {
            Self::sendable(l, &first.text, !first.files.is_empty())?;
            Ok(first)
        })?;
        Ok(())
    }
}
