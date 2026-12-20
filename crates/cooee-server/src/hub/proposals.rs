use std::{collections::HashMap, sync::Mutex};

pub use cooee_core::mcp::Proposal;
use cooee_core::mcp::{KEEP, STOP};
use cooee_core::{
    Body, Card, Change, Item, agents,
    mcp::Server,
    shed_proto::ApprovalOption,
    skills::{self, Name, Skill},
};

use super::{Hub, HubError, lock, now};

pub(crate) type Picked = Box<dyn FnOnce(&str) -> Result<String, String> + Send>;

pub(super) enum Proposed {
    Server(Server),
    Skill {
        persona: String,
        skill: Skill,
        replaces: Option<Name>,
    },
    Later(Box<dyn FnOnce() -> Result<String, String> + Send>),
    Pick(Picked),
    Secret(super::secret::Asked),
    Change(Box<cooee_core::chief::Carded>),
}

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

    fn raise_with(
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

    pub(crate) fn ask_card(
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
        let p = lock(&self.areas.proposals.proposals).remove(&(id.to_owned(), item));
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
                persona,
                skill,
                replaces,
            } => {
                let dir = self.config_dir().ok_or("no config folder")?;
                let home = agents::home(dir, &persona).map_err(|e| e.to_string())?;
                skills::folder(&home)
                    .save(&skill, replaces.as_ref())
                    .map_err(|e| e.to_string())?;
                Ok(Some(format!("saved skill {}", skill.name())))
            }
            Proposed::Later(then) => then().map(Some),
            Proposed::Secret(a) => self.drop_secret((id, item), &a, value).map(Some),
            Proposed::Change(_) | Proposed::Pick(_) => Ok(None),
        }
    }
}
