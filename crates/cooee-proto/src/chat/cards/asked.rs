mod words;

pub(crate) use words::short;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::ChatCard;
use crate::{
    chat::{Body, Item},
    shed_proto::ApprovalOption,
};

/// What every card waiting on the owner carries: its item, title, buttons and how it was answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    /// The approval item's id.
    pub item: u64,
    /// What it asks: the tool's title.
    pub title: String,
    /// Its buttons, in the agent's order.
    pub options: Vec<ApprovalOption>,
    /// The options whose answer takes Face ID.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub face_id: Vec<String>,
    /// No one has answered it yet: it sits in the chat's asks.
    #[serde(default)]
    pub waits: bool,
    /// The option taken (shed's choice, else the one tapped).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picked: Option<String>,
    /// Its line once settled (`✓ allowed · done · 0:04`, `✓ split · ada`), or why it can't be answered (`stale: …`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Its action ran and failed: the status is bad news.
    #[serde(default)]
    pub failed: bool,
    /// The tool row its action ran as, to open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<u64>,
    /// The owner's text sent with a deny.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
}

impl Item {
    fn needs_key(&self) -> bool {
        matches!(&self.body, Body::Approval { card, .. }
            if matches!(card.form.as_deref(), Some("mcp" | "routine" | "secret" | "change" | "config" | "run-card")))
    }

    /// Why answering `option` needs the owner's passkey, when it does: approving cooee's own proposal or a run card's command, or allowing a persona's action outside its space (#926).
    #[must_use]
    pub fn proof(&self, option: &str) -> Option<&'static str> {
        if option == "approve" && self.needs_key() {
            return Some("Approving this needs Face ID.");
        }
        self.proves(option)
            .then_some("Allowing this needs Face ID.")
    }

    fn proves(&self, option: &str) -> bool {
        matches!(&self.body, Body::Approval { card, .. }
            if card.request.is_some() && card.outside() && matches!(option, "allow" | "always"))
    }

    /// An approval no one has answered yet: it sits in the chat's Asks (#852), not the thread.
    #[must_use]
    pub fn waits(&self) -> bool {
        matches!(&self.body, Body::Approval { tapped: None, chosen: None, card, .. } if card.line.is_none())
    }

    /// Whether it waits on the owner as its server says, also when this version can't read it.
    #[must_use]
    pub fn open(&self) -> bool {
        self.waits() || matches!(&self.body, Body::Unknown(u) if u.waits())
    }

    /// Whether it asks the owner something, answered or not, also when this version can't read it.
    #[must_use]
    pub fn asks(&self) -> bool {
        match &self.body {
            Body::Approval { .. } => true,
            Body::Unknown(u) => u.asks(),
            _ => false,
        }
    }

    /// Whether what it asked is over: its answer was taken, or it can't be answered any more.
    #[must_use]
    pub fn closed(&self) -> bool {
        match &self.body {
            Body::Approval { chosen, card, .. } => chosen.is_some() || card.line.is_some(),
            Body::Unknown(u) => u.asks() && !u.waits(),
            _ => false,
        }
    }
}

fn ask(
    (item, card): (&Item, &crate::Card),
    (tool, options): (&str, &[ApprovalOption]),
    picked: Option<&String>,
) -> Asked {
    let open = item.waits();
    let asked = card.action.filter(|_| card.request.is_some());
    let settled = picked.map(String::as_str).filter(|_| !open);
    let (status, failed) = match (asked, settled) {
        (Some(_), Some(p)) => {
            let (line, failed) = words::outcome(card, p);
            (Some(line), failed)
        }
        (Some(_), None) => (None, false),
        (None, _) => (words::settled(card, picked), false),
    };
    Asked {
        item: item.id,
        title: tool.to_owned(),
        face_id: options
            .iter()
            .filter(|o| open && item.proof(&o.id).is_some())
            .map(|o| o.id.clone())
            .collect(),
        options: options.to_vec(),
        waits: open,
        picked: picked.cloned(),
        status,
        failed,
        row: card.reach.ran.as_ref().map(|r| r.row),
        said: card.said.clone(),
    }
}

fn persona(kind: crate::action::Kind, tool: &str, card: &crate::Card) -> super::Persona {
    let exit = card
        .reach
        .ran
        .as_ref()
        .filter(|_| kind == crate::action::Kind::Run);
    let exit = exit.and_then(|r| r.exit.or_else(|| (r.status == "completed").then_some(0)));
    super::Persona {
        sentence: words::sentence(kind, tool, card),
        touches: words::touches(kind, tool, card),
        exit,
    }
}

fn runs_in(card: &crate::Card) -> Option<&str> {
    card.reach.runs_in.as_deref().or(card.folder.as_deref())
}

const DERIVED: [&str; 6] = ["face_id", "status", "failed", "row", "persona", "folder"];

impl ChatCard {
    pub(crate) fn drawn_by(body: &Body, sent: &Value) -> bool {
        let (Body::Approval { card, .. }, Ok(sent)) = (body, Self::deserialize(sent)) else {
            return false;
        };
        let Some(id) = sent.ask().map(|a| a.item) else {
            return false;
        };
        let item = Item {
            id,
            at: 0,
            seq: 0,
            speaker: String::new(),
            body: body.clone(),
            reactions: Vec::new(),
        };
        let facts = |drawn: &Self| {
            let mut drawn = serde_json::to_value(drawn).unwrap_or_default();
            if let Some(o) = drawn.as_object_mut() {
                o.retain(|k, _| !DERIVED.contains(&k.as_str()));
            }
            drawn
        };
        let runs = sent
            .folder()
            .is_none_or(|f| runs_in(card).is_some_and(|k| words::is_short_of(f, k)));
        runs && Self::asked(&item).is_some_and(|ours| facts(&ours) == facts(&sent))
    }

    fn folder(&self) -> Option<&str> {
        match self {
            Self::Approval { folder, .. } | Self::Run { folder, .. } => folder.as_deref(),
            _ => None,
        }
    }

    /// The card approval item `item` draws: by its form, a run card, a secret, a config change, a proposal, a thread pick, or an approval.
    #[must_use]
    pub fn asked(item: &Item) -> Option<Self> {
        let Body::Approval {
            tool,
            options,
            tapped,
            chosen,
            card,
        } = &item.body
        else {
            return None;
        };
        let ask = ask(
            (item, card),
            (tool, options),
            chosen.as_ref().or(tapped.as_ref()),
        );
        let detail = card.detail.clone().unwrap_or_default();
        let folder = runs_in(card).map(words::short);
        let paths = card.reach.paths.clone();
        Some(match card.form.as_deref() {
            Some("run-card") => Self::Run {
                ask,
                command: detail,
                folder,
                why: card.why.clone(),
                paths,
            },
            Some("secret") => Self::Secret { ask, name: detail },
            Some("config") => Self::Config { ask, diff: detail },
            Some("mcp" | "routine") => Self::Proposal { ask, detail },
            Some("thread") => Self::Thread { ask, detail },
            _ => Self::Approval {
                ask,
                action: card.action,
                persona: card
                    .action
                    .filter(|_| card.request.is_some())
                    .map(|kind| persona(kind, tool, card)),
                subject: tool.clone(),
                folder,
                why: card.why.clone(),
                paths,
                outside: card.outside(),
                detail: card.detail.clone(),
            },
        })
    }
}

#[cfg(test)]
mod tests;
