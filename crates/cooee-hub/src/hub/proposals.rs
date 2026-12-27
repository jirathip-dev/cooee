use std::{collections::HashMap, sync::Mutex};

pub use cooee_core::mcp::Proposal;
use cooee_core::mcp::{KEEP, STOP};
use cooee_core::{
    Body, Card, Change, Item,
    agents::Home,
    chief,
    mcp::Server,
    memory,
    shed_proto::ApprovalOption,
    skills::{self, Name, Skill},
};

use super::{Hub, HubError, lock, now};

pub(crate) type Picked = Box<dyn FnOnce(&str) -> Result<String, String> + Send>;

pub(super) enum Proposed {
    Server(Server),
    Skill {
        home: Home,
        skill: Skill,
        replaces: Option<Name>,
    },
    Memory(Home, memory::Edit),
    Persona(Box<super::setup::Edit>),
    Later(Box<dyn FnOnce() -> Result<String, String> + Send>),
    Pick(Picked),
    Secret(super::secret::Asked),
    Change(Box<cooee_core::chief::Carded>),
}

impl Proposed {
    fn home(&self) -> Option<&Home> {
        match self {
            Self::Skill { home, .. } | Self::Memory(home, _) => Some(home),
            Self::Persona(edit) => Some(&edit.home),
            Self::Change(c) => match &c.change {
                chief::Change::File { home, .. } => home.as_ref(),
                _ => None,
            },
            _ => None,
        }
    }
}

const CLOSED: &str = "the chat was closed: nothing was written";
const GONE: &str = "the bot was deleted or replaced: nothing was written";

#[derive(Default)]
pub(super) struct State {
    proposals: Mutex<HashMap<(String, u64), Proposed>>,
}

impl Hub {
    /// An agent's `propose_server` in thread `id`: a card with the exact command or URL; nothing runs, and the server is added (off) only when the owner approves it with Face ID.
    #[expect(clippy::missing_errors_doc, reason = "#738: moved docs")]
    pub fn propose(&self, id: &str, token: &str, p: Proposal) -> Result<Item, HubError> {
        self.token_of(id, token)?;
        let why: String = p.why.trim().chars().take(300).collect();
        let s = p.server();
        s.check().map_err(HubError::Refused)?;
        if self.mcp()?.iter().any(|o| o.name == s.name) {
            return Err(HubError::Refused(format!(
                "there is an MCP server {} already",
                s.name
            )));
        }
        let tool = format!("add MCP server {} ({}): {why}", s.name, s.kind);
        self.raise(id, (tool, "mcp", s.shown()), Proposed::Server(s))
    }

    pub(super) fn raise(
        &self,
        id: &str,
        card: (String, &str, String),
        p: Proposed,
    ) -> Result<Item, HubError> {
        let options = [("approve", "approve"), ("decline", "decline")];
        self.raise_with(id, card, &options, p)
    }

    pub(super) fn raise_with(
        &self,
        id: &str,
        (tool, form, detail): (String, &str, String),
        options: &[(&str, &str)],
        p: Proposed,
    ) -> Result<Item, HubError> {
        let option = |(o, name): &(&str, &str)| ApprovalOption {
            id: (*o).to_owned(),
            name: (*name).to_owned(),
            kind: String::new(),
        };
        let body = Body::Approval {
            tool,
            options: options.iter().map(option).collect(),
            tapped: None,
            chosen: None,
            card: Card {
                form: Some(form.to_owned()),
                detail: Some(detail),
                ..Card::default()
            },
        };
        let live = self.live(id)?;
        let mut live = lock(&live);
        let item = live.chat.push(now(), 0, body);
        live.publish(self, vec![Change::Item(item.clone())])?;
        lock(&self.areas.proposals.proposals).insert((id.to_owned(), item.id), p);
        Ok(item)
    }

    /// A card in thread `id` saying `tool` and `detail`; approving it (with Face ID) runs `then` (#261).
    #[expect(clippy::missing_errors_doc, reason = "#738: moved docs")]
    pub fn propose_later(
        &self,
        id: &str,
        (tool, detail): (String, String),
        then: Box<dyn FnOnce() -> Result<String, String> + Send>,
    ) -> Result<Item, HubError> {
        self.raise(id, (tool, "routine", detail), Proposed::Later(then))
    }

    pub fn ask_keep(&self, id: &str, what: String, then: Picked) -> Result<Item, HubError> {
        let options = [(KEEP, "Keep running"), (STOP, "Stop")];
        self.raise_with(
            id,
            (what, "keep", String::new()),
            &options,
            Proposed::Pick(then),
        )
    }

    pub fn ask_card(
        &self,
        id: &str,
        (what, detail): (String, String),
        allowed: Box<dyn FnOnce() -> Result<String, String> + Send>,
    ) -> Result<Item, HubError> {
        self.raise(id, (what, "tool", detail), Proposed::Later(allowed))
    }

    /// Why answering `option` on item `item` of thread `id` needs Face ID, when it does: cooee's own proposals, a persona's Allow outside its space.
    #[must_use]
    pub fn proof(&self, id: &str, item: u64, option: &str) -> Option<&'static str> {
        let live = self.live(id).ok()?;
        let live = lock(&live);
        let card = live.chat.items.iter().find(|i| i.id == item)?;
        card.proof(option)
    }

    pub(super) fn proposal_answer(
        &self,
        id: &str,
        item: u64,
        option: &str,
        value: Option<&str>,
    ) -> Result<Option<String>, String> {
        let p = self.proposal(id, item);
        match p {
            Some(Proposed::Pick(then)) => return then(option).map(Some),
            None if [KEEP, STOP].contains(&option) => {
                return Err(
                    "this card ran out (cooee restarted): resume it in Settings › routines"
                        .to_owned(),
                );
            }
            _ => {}
        }
        if let Some(Proposed::Change(c)) = &p {
            return self
                .change_answer((id, item), c, option == "approve", value)
                .map(Some);
        }
        if option != "approve" {
            return Ok(Some("declined".to_owned()));
        }
        match p.ok_or("this proposal ran out (cooee restarted): ask the agent again")? {
            Proposed::Server(s) => self.add_mcp(s).map(Some).map_err(|e| e.to_string()),
            Proposed::Skill {
                home,
                skill,
                replaces,
            } => {
                skills::change(&home, |to| to.save(&skill, replaces.as_ref()))
                    .map_err(|e| e.to_string())?;
                Ok(Some(format!("saved skill {}", skill.name())))
            }
            Proposed::Memory(home, e) => {
                let kept = memory::remember(&home, memory::By::Persona, &e, now());
                let kept = kept.map_err(|e| e.to_string())?;
                let said = kept.map(|n| format!("kept as [{}]", n.id));
                Ok(Some(said.unwrap_or_else(|| "forgotten".to_owned())))
            }
            Proposed::Later(then) => then().map(Some),
            Proposed::Secret(a) => self.drop_secret((id, item), &a, value).map(Some),
            Proposed::Change(_) | Proposed::Pick(_) | Proposed::Persona(_) => Ok(None),
        }
    }

    pub(super) fn proposal(&self, id: &str, item: u64) -> Option<Proposed> {
        lock(&self.areas.proposals.proposals).remove(&(id.to_owned(), item))
    }

    pub(super) fn drop_abandoned(&self) {
        let held: Vec<(String, u64, Option<Home>)> = lock(&self.areas.proposals.proposals)
            .iter()
            .map(|((id, item), p)| (id.clone(), *item, p.home().cloned()))
            .collect();
        for (id, item, home) in held {
            let Ok(live) = self.entry(&id) else {
                drop(self.proposal(&id, item));
                continue;
            };
            let Some(home) = home else { continue };
            let closed = lock(&live).meta.closed;
            if !closed && !home.gone() {
                continue;
            }
            let why = if closed { CLOSED } else { GONE };
            if let Err(e) = self.ran_out(&id, item, why) {
                cooee_core::note!("cooee: {id}: a card that ran out: {e}");
            }
        }
    }

    fn ran_out(&self, id: &str, item: u64, why: &str) -> Result<(), HubError> {
        let live = self.live(id)?;
        let mut live = lock(&live);
        if !live.chat.items.iter().any(|i| i.id == item && i.waits()) {
            return Ok(());
        }
        drop(self.proposal(id, item));
        let done = live.chat.update(item, 0, |b| {
            if let Body::Approval { card, .. } = b {
                card.line = Some(why.to_owned());
            }
        });
        Ok(live.publish(self, done.map(Change::Item).into_iter().collect())?)
    }
}

#[cfg(test)]
mod tests;
