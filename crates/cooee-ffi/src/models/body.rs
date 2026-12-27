use cooee_proto::action::Kind;
use cooee_proto::{Body, ChatCard, Folded, Item, Unknown};

use super::{ChatFile, card::CardView};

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

/// What a step of `kind` on `subject` is doing now: `Reading notes.md`.
#[uniffi::export]
#[must_use]
pub fn step_phrase(kind: Kind, subject: &str) -> String {
    kind.doing(subject)
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
#[allow(
    clippy::large_enum_variant,
    reason = "UniFFI hands Swift the values, so a card can't be boxed"
)]
/// What a row holds. A card carries the line it folds to once answered.
pub enum ItemBody {
    You {
        text: String,
        files: Vec<String>,
        voice: bool,
    },
    Agent {
        text: String,
    },
    Tool {
        kind: Kind,
        subject: String,
        status: ToolStatus,
    },
    Card {
        card: CardView,
        folded: Option<Folded>,
    },
    File {
        file: ChatFile,
    },
    Note {
        text: String,
    },
}

impl ItemBody {
    pub(crate) fn new(item: &Item) -> Self {
        if let Some(card) = ChatCard::asked(item) {
            return Self::Card {
                card: CardView::new(&card),
                folded: card.folded(None),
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
                card: CardView::new(&reply.card),
                folded: reply.card.folded(reply.sent.as_ref()),
            },
            Body::File(file) => Self::File { file: file.into() },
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
            Body::Unknown(_) => Self::Note {
                text: Unknown::LINE.to_owned(),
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
    fn a_bot_s_file_comes_with_its_words() {
        let sent = r#"{"id":4,"at":1,"kind":"file","name":"1-0-a.pdf","title":"Plan","size":84000,"parts":2}"#;
        let ItemBody::File { file } = body(sent) else {
            panic!("not a file");
        };
        assert_eq!(file.about, "2 pages · 84 KB");
        assert_eq!(file.save_as, "Plan.pdf");
    }

    #[test]
    fn a_kind_this_app_does_not_know_asks_for_an_update() {
        for newer in [
            r#"{"id":5,"at":1,"kind":"hologram","speaker":"ada","beams":[1,2]}"#,
            r#"{"id":5,"at":1,"kind":"card","card":{"kind":"map","places":[]}}"#,
            r#"{"id":5,"at":1,"kind":"approval","tool":"Scan","options":[{"id":"approve","name":"Approve","kind":""}],"form":"retina","card":{"kind":"retina"}}"#,
        ] {
            let text = "Update Cooee to see this".into();
            assert_eq!(body(newer), ItemBody::Note { text });
        }
    }

    #[test]
    fn a_persona_s_choice_card_carries_its_answer() {
        let card = r#"{"id":3,"at":1,"kind":"card","card":{"kind":"choice","question":"Go?","options":[
            {"value":"y","label":"Yes"},{"value":"n","label":"No"}],"recommended":"y"},
            "sent":{"answer":{"kind":"choice","choice":"y"},"line":"Yes","by":"iPhone","at":2}}"#;
        let ItemBody::Card { folded, .. } = body(card) else {
            panic!("not a card");
        };
        assert_eq!(folded.unwrap().text, "You picked Yes");
    }
}
