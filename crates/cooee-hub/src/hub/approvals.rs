use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use cooee_core::{
    Body, Calls as _, Change, Item, Thread,
    agents::{self, Agent, Home},
    rules::{Asked, Place, Request, Rules, approval},
    shed_proto::EventKind,
};

use super::{
    Hub, HubError,
    away::{folder, machine, runs_there},
    live::Live,
    lock, now,
};

fn starts_in(persona: &Agent, thread: &Thread) -> Option<PathBuf> {
    let there = || machine(&thread.terminal).and_then(|_| thread.folder.clone());
    persona.work_folder().or_else(there)
}

impl Hub {
    pub(super) fn asked(&self, live: &mut Live, seq: u64, request: EventKind) -> Vec<Change> {
        let EventKind::ApprovalRequest {
            id,
            tool,
            options,
            call,
            ..
        } = request
        else {
            return Vec::new();
        };
        let request = Request::of(&tool, call.as_ref());
        let action = self.providers.action(&live.meta.agent, &request.call());
        let action = request.real(action);
        let persona = self.persona(&live.meta.profile);
        let place = self.place_of(&persona, &live.meta);
        let who = (live.meta.agent.as_str(), persona.policy.as_deref());
        let rules = self.rules_in(&persona, &live.meta);
        let verdict = rules.judge(&self.providers, who, (&action, &request), &place);
        let mut asked = Asked::of(id, &options, &action, &place.folder);
        asked.rule = place.narrowed(&action, asked.rule);
        if let Some(option) = asked.ruled(&verdict) {
            match self
                .shed
                .approve(&live.meta.terminal, option, Some(&asked.id))
            {
                Ok(()) => {
                    let row = request.tool_call.as_deref().zip(verdict.rule);
                    let row = row.and_then(|(c, r)| live.chat.ruled(c, r.words()));
                    return row.map(Change::Item).into_iter().collect();
                }
                Err(e) => cooee_core::note!("cooee: {}: a rule's answer: {e}", live.meta.id),
            }
        }
        let body = approval(action, asked, &place, &request);
        vec![Change::Item(live.chat.push(now(), seq, body))]
    }

    fn place_of(&self, persona: &Agent, thread: &Thread) -> Place {
        let folder = thread.folder.clone();
        let scratch = folder.is_none();
        let folder = folder.unwrap_or_else(|| self.scratch.join(&thread.id));
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let ours = self.config_dir().into_iter().chain([self.data.as_path()]);
        let ours = ours.flat_map(|p| [Some(p.to_path_buf()), p.canonicalize().ok()]);
        Place {
            loose: persona.work_folder().is_none() && home.is_some_and(|h| h.starts_with(&folder)),
            private: ours.flatten().collect(),
            own: self.rules_home(persona).map(|h| h.path().to_path_buf()),
            folder,
            scratch,
        }
    }

    pub(super) fn rules_home(&self, persona: &Agent) -> Option<Home> {
        let config = self.config_dir()?;
        agents::home(config, &persona.id).ok()
    }

    pub(super) fn rules_of(&self, persona: &Agent) -> Rules {
        self.rules_at(persona, persona.work_folder().as_deref())
    }

    fn rules_in(&self, persona: &Agent, thread: &Thread) -> Rules {
        self.rules_at(persona, starts_in(persona, thread).as_deref())
    }

    /// Where the starter rules of `persona` allow reading: its work folder, or its folder on the bots' computer while that is on.
    #[must_use]
    pub fn rules_folder(&self, persona: &Agent) -> Option<PathBuf> {
        let on = || runs_there(&persona.agent) && self.computer_on();
        let there = || folder(persona).filter(|_| on());
        persona.work_folder().or_else(there)
    }

    fn rules_at(&self, persona: &Agent, folder: Option<&Path>) -> Rules {
        let home = self.rules_home(persona);
        home.map_or_else(Rules::default, |h| Rules::load(&h, folder))
    }

    pub(super) fn shed_approve(
        &self,
        live: &Mutex<Live>,
        terminal: &str,
        tapped: Item,
        option: &str,
    ) -> Result<Option<Item>, HubError> {
        let card = match &tapped.body {
            Body::Approval { card, .. } => Some(card),
            _ => None,
        };
        let asked = card.and_then(|c| c.request.as_deref().cloned());
        let ask = card.and_then(|c| c.reach.ask.as_deref());
        let sent = match &asked {
            None => self.shed.approve(terminal, option, ask).map_err(Into::into),
            Some(a) => {
                let thread = lock(live).meta.clone();
                self.answer(&thread, terminal, a, option)
            }
        };
        let mut live = lock(live);
        let done = live.chat.update(tapped.id, 0, |b| {
            if let Body::Approval {
                tapped,
                chosen,
                card,
                ..
            } = b
            {
                match &sent {
                    Ok(()) if asked.is_some() => *chosen = Some(option.to_owned()),
                    Ok(()) => {}
                    Err(_) => {
                        *tapped = None;
                        card.said = None;
                    }
                }
            }
        });
        let over = matches!(
            live.chat.turn.state.as_str(),
            "done" | "error" | "ended" | "unconnected"
        );
        if sent.is_err() && over {
            let closed = live.chat.moved_on(0);
            live.publish(self, closed)?;
        } else if sent.is_err() || asked.is_some() {
            live.publish(self, done.clone().map(Change::Item).into_iter().collect())?;
        } else {
            self.settled(&live.meta, tapped.id);
        }
        sent.map(|()| done.or(Some(tapped)))
    }

    fn answer(
        &self,
        thread: &Thread,
        terminal: &str,
        a: &Asked,
        option: &str,
    ) -> Result<(), HubError> {
        let harness = a.harness(option).map_err(HubError::Refused)?;
        if option == "always" {
            let persona = self.persona(&thread.profile);
            let home = self.rules_home(&persona).ok_or_else(|| {
                HubError::Refused("this persona has no space to keep rules in".to_owned())
            })?;
            Rules::add(
                &home,
                starts_in(&persona, thread).as_deref(),
                a.always(now()),
            )
            .map_err(|e| HubError::Refused(format!("the rule wasn't saved: {e}")))?;
        }
        Ok(self.shed.approve(terminal, harness, Some(&a.id))?)
    }
}

#[cfg(test)]
mod tests;
