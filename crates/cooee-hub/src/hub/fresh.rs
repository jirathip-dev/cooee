use std::path::PathBuf;

use cooee_core::{Body, Change, Item};

use super::{
    Hub, HubError, Recipe, Seed, away::machine, live::Live, lock, now, queue::free, relaunch::busy,
};

mod over;
mod summary;
mod told;

pub(super) use over::Leaves;
use summary::went_on;
pub(super) use summary::{Refresh, Summary};
pub(super) use told::Told;

const HOUR: u64 = 3_600_000;
const ESTIMATED_WINDOW: u64 = 200_000;
const CARRIED: &str = "[Earlier in this chat, summarized by you before this fresh session:]";

pub(super) struct State {
    context_pct: u64,
    quiet_ms: u64,
}

impl State {
    pub(super) fn open(seed: &Seed<'_>) -> Self {
        let f = seed.config.fresh;
        Self {
            context_pct: f.context_pct,
            quiet_ms: f.quiet_hours.saturating_mul(HOUR),
        }
    }
}

fn said(i: &Item) -> Option<&str> {
    match &i.body {
        Body::You { text, .. } | Body::Agent { text, .. } => Some(text),
        _ => None,
    }
}

impl Hub {
    #[must_use]
    pub(crate) fn fresh_due(&self, id: &str) -> bool {
        let Ok(live) = self.live(id) else {
            return false;
        };
        self.due(&lock(&live))
    }

    fn due(&self, l: &Live) -> bool {
        let taken = busy(l) || l.unanswered() || l.reach.refresh != Refresh::No;
        if !l.meta.persona_chat() || !free(l) || taken {
            return false;
        }
        let items = &l.chat.items;
        let from = items
            .iter()
            .rposition(|i| matches!(i.body, Body::Fresh { .. }))
            .map_or(0, |at| at + 1);
        let since: Vec<&str> = items.iter().skip(from).filter_map(said).collect();
        let fresh = |i: &&Item| said(i).is_some() || matches!(i.body, Body::Fresh { .. });
        let last = items.iter().rev().find(fresh);
        let (Some(last), false) = (last, since.is_empty()) else {
            return false;
        };
        let f = &self.areas.fresh;
        let estimate = || {
            let chars: usize = since.iter().map(|t| t.chars().count()).sum();
            (
                u64::try_from(chars).unwrap_or(u64::MAX) / 4,
                ESTIMATED_WINDOW,
            )
        };
        let (used, size) = l
            .chat
            .turn
            .context
            .as_ref()
            .and_then(|u| Some((u.used?, u.size?)))
            .unwrap_or_else(estimate);
        let full = size > 0 && used.saturating_mul(100) >= size.saturating_mul(f.context_pct);
        full || now().saturating_sub(last.at) >= f.quiet_ms
    }

    pub(crate) fn renew(
        &self,
        id: &str,
        recipe: &Recipe,
        summary: Option<&str>,
    ) -> Result<(), HubError> {
        let renewed = self.renewed(id, recipe, summary);
        if summary.is_some() {
            let live = self.live(id)?;
            lock(&live).reach.refresh = Refresh::No;
        }
        renewed
    }

    fn renewed(&self, id: &str, recipe: &Recipe, summary: Option<&str>) -> Result<(), HubError> {
        let (t, _) = self.thread(id)?;
        let (folder, agent) = match summary {
            Some(_) => {
                let folder = t.folder.clone().unwrap_or_else(|| self.scratch.join(id));
                (folder, t.agent.clone())
            }
            None => self.idle(id)?,
        };
        if !t.persona_chat() {
            return Err(HubError::Refused(
                "only a persona's chat starts fresh".to_owned(),
            ));
        }
        let moves = self.away(&agent, recipe);
        let moves = moves.filter(|_| t.folder.as_deref().is_none_or(|f| self.unplaced(f)));
        let away = moves.is_some() || machine(&t.terminal).is_some();
        let folder = moves.cloned().unwrap_or(folder);
        let terminal = self.terminal(format!("cooee-{id}-{:x}n", now()), away);
        self.make_folder(&terminal, &folder)?;
        let session = self.start_terminal(id, (&terminal, &folder), &agent, recipe)?;
        let live = self.live(id)?;
        let mut l = lock(&live);
        let stale = l.reach.refresh == Refresh::Overtaken || l.meta.terminal != t.terminal;
        if summary.is_some() && stale {
            drop(l);
            self.discard(&terminal);
            return Err(went_on());
        }
        if l.meta.closed {
            drop(l);
            self.discard(&terminal);
            return Err(HubError::Refused("the thread is closed".to_owned()));
        }
        if summary.is_none() {
            self.overtaken(&mut l);
        }
        let old = self.renewing(&mut l, (&terminal, moves.map(|_| folder)), recipe, summary)?;
        drop(l);
        if let Err(e) = self.settle(id, &terminal, &session) {
            cooee_core::note!("cooee: {id}: model: {e}");
        }
        self.discard(&old);
        Ok(())
    }

    fn renewing(
        &self,
        l: &mut Live,
        (terminal, folder): (&str, Option<PathBuf>),
        recipe: &Recipe,
        summary: Option<&str>,
    ) -> Result<String, HubError> {
        let old = std::mem::replace(&mut l.meta.terminal, terminal.to_owned());
        let carried = summary.map(|s| format!("{CARRIED}\n{}", s.trim()));
        let brief = [Some(recipe.instructions.trim()), carried.as_deref()];
        let brief: Vec<&str> = brief
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect();
        l.meta.handover = brief.join("\n\n");
        l.meta.skills.clone_from(&recipe.skills);
        l.meta.session.clear();
        if folder.is_some() {
            l.meta.folder = folder;
        }
        l.chat.turn.context = None;
        l.chat.turn.doing = None;
        l.chat.turn.text.clear();
        "done".clone_into(&mut l.chat.turn.state);
        self.retarget(&old, terminal);
        self.save(l)?;
        let turn = l.chat.turn.clone();
        l.publish(self, vec![Change::State(turn)])?;
        let divider = Body::Fresh {
            summary: summary.unwrap_or_default().to_owned(),
        };
        let said = |i: &&mut Item| matches!(&i.body, Body::Agent { text, .. } if Some(text.as_str()) == summary);
        let item = match (summary, l.chat.items.iter_mut().rev().find(said)) {
            (None, _) => Some(l.chat.push(now(), 0, divider)),
            (Some(_), Some(item)) => {
                item.body = divider;
                Some(item.clone())
            }
            (Some(_), None) => None,
        };
        l.publish(self, item.map(Change::Item).into_iter().collect())?;
        Ok(old)
    }
}

#[cfg(test)]
mod tests;
