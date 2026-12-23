//! What a chat row holds, typed for its view ([`ItemBody`]): the owner's message, the agent's reply, a tool row by
//! kind of action and state, a card, or a one-line note. Swift draws it and never re-reads the item's JSON.

use cooee_proto::action::Kind;
use cooee_proto::{Body, ChatCard, Item};

use super::card::CardView;

/// A tool row's state: ACP's `pending`/`in_progress` run, `completed` is done, `failed` failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ToolStatus {
    Running,
    Done,
    Failed,
}

impl ToolStatus {
    /// The state `status` names; anything else is still running, as the legacy rows drew it.
    #[must_use]
    pub fn of(status: &str) -> Self {
        match status {
            "completed" | "done" => Self::Done,
            "failed" | "error" => Self::Failed,
            _ => Self::Running,
        }
    }
}

/// What a row holds.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
#[allow(
    clippy::large_enum_variant,
    reason = "UniFFI hands Swift the values, so a card can't be boxed"
)]
pub enum ItemBody {
    /// The owner's message: its text, its files' names, and whether it was spoken.
    You {
        text: String,
        files: Vec<String>,
        voice: bool,
    },
    /// The agent's reply, in markdown.
    Agent { text: String },
    /// A tool call: what it did, to what, and how it went.
    Tool {
        kind: Kind,
        subject: String,
        status: ToolStatus,
    },
    /// A card: the persona's own, or one waiting on the owner.
    Card { card: CardView },
    /// Anything else, as one quiet line (a note, a link, a routine's run, an ended session).
    Note { text: String },
}

impl ItemBody {
    pub(crate) fn new(item: &Item) -> Self {
        if let Some(card) = ChatCard::asked(item) {
            return Self::Card {
                card: CardView::new(&card, None),
            };
        }
        match &item.body {
            Body::You {
                text, files, via, ..
            } => Self::You {
                text: text.clone(),
                files: files.clone(),
                voice: via.is_some(),
            },
            Body::Agent { text, .. } => Self::Agent { text: text.clone() },
            Body::Tool {
                subject,
                action,
                status,
                ..
            } => Self::Tool {
                kind: *action,
                subject: subject.clone(),
                status: ToolStatus::of(status),
            },
            Body::Card(reply) => Self::Card {
                card: CardView::new(&reply.card, reply.sent.as_ref().map(|s| s.line.clone())),
            },
            Body::Approval { tool, .. } => Self::Note { text: tool.clone() },
            Body::Plan { entries } => Self::Note {
                text: format!("Plan · {} steps", entries.len()),
            },
            Body::Link { text, .. }
            | Body::Ask { text, .. }
            | Body::Note { text }
            | Body::Ended { text } => Self::Note { text: text.clone() },
            Body::Routine { name, when, .. } => Self::Note {
                text: format!("{name} · {when}"),
            },
            Body::Fresh { summary } => Self::Note {
                text: summary.clone(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cooee_proto::api::codec;

    fn body(json: &str) -> ItemBody {
        ItemBody::new(&codec::decode::<Item>(json.as_bytes()).unwrap())
    }

    #[test]
    fn a_tool_row_keeps_its_kind_subject_and_state() {
        let tool = r#"{"id":1,"at":1,"kind":"tool","call":"c","title":"cargo test","action":"run","status":"failed"}"#;
        assert_eq!(
            body(tool),
            ItemBody::Tool {
                kind: Kind::Run,
                subject: "cargo test".into(),
                status: ToolStatus::Failed
            }
        );
        let old = r#"{"id":2,"at":1,"kind":"tool","call":"c","title":"Plan the fix","status":"in_progress"}"#;
        assert!(matches!(
            body(old),
            ItemBody::Tool {
                kind: Kind::Other,
                status: ToolStatus::Running,
                ..
            }
        ));
    }

    #[test]
    fn the_owner_s_message_and_a_reply_come_typed() {
        let you = r#"{"id":1,"at":1,"kind":"you","text":"hi","random_id":"r","files":["a.pdf"],"via":"voice"}"#;
        assert_eq!(
            body(you),
            ItemBody::You {
                text: "hi".into(),
                files: vec!["a.pdf".into()],
                voice: true
            }
        );
        let agent = r#"{"id":2,"at":1,"kind":"agent","text":"**ok**","stop_reason":"end_turn"}"#;
        assert_eq!(
            body(agent),
            ItemBody::Agent {
                text: "**ok**".into()
            }
        );
    }

    #[test]
    fn a_persona_s_choice_card_carries_its_answer() {
        let card = r#"{"id":3,"at":1,"kind":"card","card":{"kind":"choice","question":"Go?","options":[
            {"value":"y","label":"Yes"},{"value":"n","label":"No"}],"recommended":"y"},
            "sent":{"answer":{"kind":"choice","choice":"y"},"line":"Yes","by":"iPhone","at":2}}"#;
        let ItemBody::Card {
            card: CardView::Choice {
                options, answered, ..
            },
        } = body(card)
        else {
            panic!("not a choice");
        };
        assert_eq!((options.len(), answered.as_deref()), (2, Some("Yes")));
    }
}
