use cooee_proto::action::Kind;
use cooee_proto::{Body, ChatCard};

use super::Chat;
use crate::shared::lane::{Lane, elapsed};
use crate::shared::markdown::{Block, parse};

/// How a tool call went (ACP's status).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStatus {
    Done,
    Running,
    Failed,
}

impl ToolStatus {
    #[must_use]
    pub fn of(status: &str) -> Self {
        match status {
            "completed" => Self::Done,
            "failed" => Self::Failed,
            _ => Self::Running,
        }
    }
}

/// One row of the chat pane.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    You {
        text: String,
        files: Vec<String>,
    },
    Speaker {
        name: String,
    },
    Agent {
        blocks: Vec<Block>,
        streaming: bool,
    },
    Tool {
        verb: String,
        subject: String,
        status: ToolStatus,
    },
    Card {
        thread: String,
        card: Box<ChatCard>,
    },
    Note(String),
    Working {
        time: String,
    },
    Queued {
        text: String,
        random_id: String,
    },
    Unsent {
        text: String,
    },
}

fn verb(kind: Kind) -> &'static str {
    match kind {
        Kind::Read => "read",
        Kind::Edit => "edit",
        Kind::Run => "run",
        Kind::Search => "search",
        Kind::Fetch => "fetch",
        Kind::Tool | Kind::Other => "tool",
    }
}

fn row(thread: &str, body: &Body, item: &cooee_proto::Item) -> Option<Row> {
    Some(match body {
        Body::You { text, files, .. } => Row::You {
            text: text.clone(),
            files: files.clone(),
        },
        Body::Agent { text, .. } => Row::Agent {
            blocks: parse(text),
            streaming: false,
        },
        Body::Tool {
            subject,
            action,
            status,
            ..
        } => Row::Tool {
            verb: verb(*action).to_owned(),
            subject: subject.clone(),
            status: ToolStatus::of(status),
        },
        Body::Approval { .. } => Row::Card {
            thread: thread.to_owned(),
            card: Box::new(ChatCard::asked(item)?),
        },
        Body::Card(reply) => Row::Card {
            thread: thread.to_owned(),
            card: Box::new(reply.card.clone()),
        },
        Body::Link { text, .. } | Body::Note { text } | Body::Ended { text } => {
            Row::Note(text.clone())
        }
        Body::Ask { name, text, .. } => Row::Note(format!("{name}: {text}")),
        Body::Routine { name, when, .. } => Row::Note(format!("{name} · {when}")),
        Body::Fresh { summary } => Row::Note(summary.clone()),
        Body::Plan { .. } => return None,
    })
}

fn push(rows: &mut Vec<Row>, row: Row, name: &str) {
    let theirs = |r: &Row| matches!(r, Row::Agent { .. } | Row::Tool { .. } | Row::Card { .. });
    let last_speaker = rows.iter().rev().find_map(|r| match r {
        Row::Speaker { name } => Some(name.as_str()),
        Row::You { .. } => Some(""),
        _ => None,
    });
    let run_open = rows
        .iter()
        .rev()
        .find(|r| !matches!(r, Row::Note(_)))
        .is_some_and(|r| theirs(r) || matches!(r, Row::Speaker { .. }))
        && last_speaker == Some(name);
    if theirs(&row) && !run_open {
        rows.push(Row::Speaker {
            name: name.to_owned(),
        });
    }
    rows.push(row);
}

pub(super) fn rows(chat: &Chat, now_ms: u64) -> Vec<Row> {
    let mut rows = Vec::new();
    for item in &chat.items {
        let speaker = if item.speaker.is_empty() {
            chat.name.as_str()
        } else {
            item.speaker.as_str()
        };
        if let Some(r) = row(&chat.thread, &item.body, item) {
            push(&mut rows, r, speaker);
        }
    }
    if let Some(waiting) = &chat.waiting
        && !chat.items.iter().any(|i| i.id == waiting.id)
        && let Some(card) = ChatCard::asked(waiting)
    {
        let speaker = if waiting.speaker.is_empty() {
            chat.name.as_str()
        } else {
            waiting.speaker.as_str()
        };
        push(
            &mut rows,
            Row::Card {
                thread: chat.thread.clone(),
                card: Box::new(card),
            },
            speaker,
        );
    }
    for ask in &chat.room_asks {
        if let Some(card) = ChatCard::asked(&ask.item) {
            let speaker = if ask.member.is_empty() {
                chat.name.as_str()
            } else {
                ask.member.as_str()
            };
            push(
                &mut rows,
                Row::Card {
                    thread: ask.session.clone(),
                    card: Box::new(card),
                },
                speaker,
            );
        }
    }
    push_tail(chat, now_ms, &mut rows);
    rows
}

fn push_tail(chat: &Chat, now_ms: u64, rows: &mut Vec<Row>) {
    let working = chat.lane() == Lane::Working;
    if !chat.turn_text.is_empty() {
        let streaming = Row::Agent {
            blocks: parse(&chat.turn_text),
            streaming: working,
        };
        push(rows, streaming, &chat.name);
    }
    if working {
        let asked = chat
            .items
            .iter()
            .rev()
            .find(|i| matches!(i.body, Body::You { .. }));
        let secs = asked.map_or(0, |i| now_ms.saturating_sub(i.at) / 1000);
        rows.push(Row::Working {
            time: elapsed(secs),
        });
    }
    for q in &chat.queue {
        rows.push(Row::Queued {
            text: q.text.clone(),
            random_id: q.random_id.clone(),
        });
    }
    if let Some(pending) = &chat.pending {
        rows.push(Row::Unsent {
            text: pending.text.clone(),
        });
    }
    for (_, text) in &chat.unsent {
        rows.push(Row::Unsent { text: text.clone() });
    }
}
