mod words;

pub(crate) use words::short;

use serde::{Deserialize, Serialize};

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

impl ChatCard {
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
        let folder = card.reach.runs_in.as_ref().or(card.folder.as_ref());
        let folder = folder.map(|f| words::short(f));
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
