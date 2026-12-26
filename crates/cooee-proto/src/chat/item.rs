use crate::shed_proto::ApprovalOption;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

use super::Card;
use crate::action::Kind;

/// One row of a thread, as stored and as the page draws it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Item {
    /// Counts up from 1 per thread.
    pub id: u64,
    /// When it was made, in Unix milliseconds.
    pub at: u64,
    /// The shed event that last changed it (0 for the owner's own messages).
    #[serde(default)]
    pub seq: u64,
    /// Who said it in a room (#154): `owner` or a member's persona id; empty outside rooms.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub speaker: String,
    /// What it is.
    #[serde(flatten)]
    pub body: Body,
    /// The emoji reactions on it, oldest first (#1271).
    #[serde(default)]
    pub reactions: Vec<Reacted>,
}

/// One reaction on an [`Item`]: who reacted (`owner` or a persona id) and with which emoji.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reacted {
    /// `owner`, or the persona that reacted.
    pub by: String,
    /// The emoji.
    pub emoji: String,
}

/// How the owner's message was sent, when not typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    Voice,
}

/// What an [`Item`] holds; `kind` names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Body {
    You {
        text: String,
        random_id: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        files: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        routine: Option<crate::routines::Mark>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        via: Option<Via>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        aside: bool,
    },
    Agent {
        text: String,
        stop_reason: String,
    },
    Tool {
        call: String,
        #[serde(rename = "title")]
        subject: String,
        #[serde(default)]
        action: Kind,
        status: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ended: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ruled: Option<String>,
    },
    Approval {
        tool: String,
        options: Vec<ApprovalOption>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tapped: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chosen: Option<String>,
        #[serde(flatten, default)]
        card: Card,
    },
    Plan {
        entries: Vec<Value>,
    },
    Link {
        text: String,
        thread: String,
        title: String,
        #[serde(default)]
        out: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<u64>,
    },
    Ask {
        persona: String,
        name: String,
        text: String,
        thread: String,
        outcome: String,
        #[serde(default)]
        secs: u64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    Routine {
        routine: String,
        name: String,
        when: String,
        place: String,
    },
    #[expect(
        missing_docs,
        reason = "#776: show::Reply is the persona's card as read"
    )]
    Card(crate::agents::show::Reply),
    #[expect(missing_docs, reason = "SentFile says what it is")]
    File(super::SentFile),
    #[serde(alias = "handoff", alias = "frame", alias = "row")]
    Note {
        text: String,
    },
    Ended {
        text: String,
    },
    Fresh {
        summary: String,
    },
}

impl Serialize for Item {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Wire<'a> {
            id: u64,
            at: u64,
            seq: u64,
            #[serde(skip_serializing_if = "str::is_empty")]
            speaker: &'a str,
            #[serde(flatten)]
            body: &'a Body,
            #[serde(skip_serializing_if = "Option::is_none")]
            card: Option<super::ChatCard>,
            #[serde(skip_serializing_if = "std::ops::Not::not")]
            waits: bool,
            #[serde(skip_serializing_if = "<[_]>::is_empty")]
            reactions: &'a [Reacted],
        }
        Wire {
            id: self.id,
            at: self.at,
            seq: self.seq,
            speaker: &self.speaker,
            body: &self.body,
            card: super::ChatCard::asked(self),
            waits: self.waits(),
            reactions: &self.reactions,
        }
        .serialize(s)
    }
}

impl Item {
    /// Who a reaction is by when the owner reacts (#1271).
    pub const OWNER: &str = "owner";

    /// Each emoji on it once, and whether the owner gave it.
    #[must_use]
    pub fn given(&self) -> Vec<(String, bool)> {
        let mut given: Vec<(String, bool)> = Vec::new();
        for r in &self.reactions {
            let own = r.by == Self::OWNER;
            match given.iter_mut().find(|(e, _)| *e == r.emoji) {
                Some((_, mine)) => *mine |= own,
                None => given.push((r.emoji.clone(), own)),
            }
        }
        given
    }

    /// The answer that denies an approval with the owner's text as its value (#351).
    pub const SAY: &str = "say";

    /// An approval's deny: the agent's reject-once option, else its reject-always; on cooee's own card, whose options have no kind, the one named a deny.
    #[must_use]
    pub fn deny(&self) -> Option<&ApprovalOption> {
        let Body::Approval { options, card, .. } = &self.body else {
            return None;
        };
        let reject = |kind: &str| options.iter().find(|o| o.kind == kind);
        reject("reject_once")
            .or_else(|| reject("reject_always"))
            .or_else(|| {
                let named = |o: &&ApprovalOption| {
                    o.kind.is_empty() && matches!(o.id.as_str(), "deny" | "decline")
                };
                options.iter().find(named).filter(|_| card.form.is_some())
            })
    }

    /// Shed's own approval (no card form) with a deny that doesn't last (#351): it may be denied with the owner's text.
    #[must_use]
    pub fn sayable(&self) -> Option<&ApprovalOption> {
        let shed = matches!(&self.body, Body::Approval { card, .. } if card.form.is_none());
        self.deny().filter(|o| shed && o.kind != "reject_always")
    }
}
