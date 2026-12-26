use std::{sync::mpsc, time::Duration};

use cooee_core::{Body, Change, Item};

use super::{Hub, HubError, Recipe, Seed, away::machine, lock, now};

const HOUR: u64 = 3_600_000;
const SUMMARY_WAIT: Duration = Duration::from_secs(180);
const ESTIMATED_WINDOW: u64 = 200_000;
const ASK: &str = "This chat is about to continue in a fresh session. Write a short summary of what matters to carry on: open tasks, decisions made, and the names and facts the owner gave. Reply with the summary only.";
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

pub(super) fn key(id: &str) -> String {
    format!("fresh>{id}")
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
        let l = lock(&live);
        let busy = matches!(
            l.chat.turn.state.as_str(),
            "working" | "blocked" | "connecting"
        );
        if !l.meta.persona_chat() || l.meta.closed || busy {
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

    pub(crate) fn summarize(&self, id: &str) -> Result<String, HubError> {
        let live = self.live(id)?;
        let (terminal, was, from_idle) = {
            let mut l = lock(&live);
            let from_idle = l.was_idle();
            (
                l.meta.terminal.clone(),
                l.chat.turn.state.clone(),
                from_idle,
            )
        };
        let (tx, rx) = mpsc::channel();
        lock(&self.areas.ask.asks).insert(key(id), super::ask::Waiter::Waiting(tx));
        let got = self
            .prompt(&terminal, (&was, from_idle), (ASK, std::iter::empty()))
            .inspect_err(|e| {
                if from_idle && matches!(e, HubError::Unsure(_)) {
                    self.idle_again(&terminal);
                }
            })
            .and_then(|()| {
                rx.recv_timeout(SUMMARY_WAIT)
                    .map_err(|_| HubError::Refused("no summary in time".to_owned()))
            });
        lock(&self.areas.ask.asks).remove(&key(id));
        let summary = got?;
        let reply = |i: &Item| matches!(&i.body, Body::Agent { text, .. } if *text == summary);
        let divider = Body::Fresh {
            summary: summary.clone(),
        };
        self.revise(id, reply, |i| i.body = divider)?;
        Ok(summary)
    }

    pub(crate) fn renew(
        &self,
        id: &str,
        recipe: &Recipe,
        summary: Option<&str>,
    ) -> Result<(), HubError> {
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
        let old = std::mem::replace(&mut l.meta.terminal, terminal.clone());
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
        if moves.is_some() {
            l.meta.folder = Some(folder);
        }
        l.chat.turn.context = None;
        "done".clone_into(&mut l.chat.turn.state);
        self.retarget(&old, &terminal);
        self.save(&l)?;
        let turn = l.chat.turn.clone();
        l.publish(self, vec![Change::State(turn)])?;
        if summary.is_none() {
            let divider = Body::Fresh {
                summary: String::new(),
            };
            let item = l.chat.push(now(), 0, divider);
            l.publish(self, vec![Change::Item(item)])?;
        }
        drop(l);
        if let Err(e) = self.settle(id, &terminal, &session) {
            cooee_core::note!("cooee: {id}: model: {e}");
        }
        self.discard(&old);
        Ok(())
    }
}
