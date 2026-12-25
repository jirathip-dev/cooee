use cooee_proto::action::Kind;
use cooee_proto::agents::show::Reply;
use cooee_proto::{Body, ChatCard, Failure, Folded, Item};

use super::Chat;
use crate::shared::clock::Clock;
use crate::shared::lane::Lane;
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

/// A message to react to, and its reactions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub item: u64,
    /// Each emoji once, and whether the owner gave it.
    pub emojis: Vec<(String, bool)>,
}

impl Mark {
    fn of(item: &Item) -> Self {
        let mut emojis: Vec<(String, bool)> = Vec::new();
        for r in &item.reactions {
            let own = r.by == Item::OWNER;
            match emojis.iter_mut().find(|(e, _)| *e == r.emoji) {
                Some((_, mine)) => *mine |= own,
                None => emojis.push((r.emoji.clone(), own)),
            }
        }
        Self {
            item: item.id,
            emojis,
        }
    }
}

/// One row of the chat pane.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Day(String),
    You {
        text: String,
        files: Vec<String>,
        mark: Mark,
    },
    Speaker {
        name: String,
    },
    Agent {
        blocks: Vec<Block>,
        streaming: bool,
        mark: Option<Mark>,
    },
    Tool {
        verb: String,
        subject: String,
        status: ToolStatus,
    },
    Card {
        thread: String,
        item: u64,
        card: Box<ChatCard>,
    },
    Folded(Folded),
    Failed(Failure),
    Note(String),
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

fn card(thread: &str, item: u64, card: ChatCard) -> Row {
    Row::Card {
        thread: thread.to_owned(),
        item,
        card: Box::new(card),
    }
}

fn asked(thread: &str, item: &Item) -> Option<Row> {
    let asks = ChatCard::asked(item)?;
    let folded = asks.folded(None).map(Row::Folded);
    Some(folded.unwrap_or_else(|| card(thread, item.id, asks)))
}

fn own(thread: &str, item: &Item, reply: &Reply) -> Row {
    if let Some(folded) = reply.card.folded(reply.sent.as_ref()) {
        return Row::Folded(folded);
    }
    let blocks = match &reply.card {
        ChatCard::Prose { markdown } => parse(markdown),
        ChatCard::Table(t) => {
            let title = (!t.title.is_empty()).then(|| parse(&t.title));
            let rows = std::iter::once(&t.columns).chain(&t.rows).cloned();
            let table = Block::Table(rows.collect());
            title.into_iter().flatten().chain([table]).collect()
        }
        other => return card(thread, item.id, other.clone()),
    };
    Row::Agent {
        blocks,
        streaming: false,
        mark: Some(Mark::of(item)),
    }
}

fn row(thread: &str, body: &Body, item: &Item) -> Option<Row> {
    Some(match body {
        Body::You { text, files, .. } => Row::You {
            text: text.clone(),
            files: files.clone(),
            mark: Mark::of(item),
        },
        Body::Agent { text, .. } => Row::Agent {
            blocks: parse(text),
            streaming: false,
            mark: Some(Mark::of(item)),
        },
        Body::Tool {
            subject,
            action,
            status,
            ..
        } => match ToolStatus::of(status) {
            ToolStatus::Running => return None,
            status => Row::Tool {
                verb: verb(*action).to_owned(),
                subject: subject.clone(),
                status,
            },
        },
        Body::Approval { .. } => asked(thread, item)?,
        Body::Card(reply) => own(thread, item, reply),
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
    let theirs = |r: &Row| {
        matches!(
            r,
            Row::Agent { .. }
                | Row::Tool { .. }
                | Row::Card { .. }
                | Row::Folded(_)
                | Row::Failed(_)
        )
    };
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

pub(super) fn rows(chat: &Chat, clock: Clock) -> Vec<Row> {
    let mut rows = Vec::new();
    let failure = Failure::of(&chat.turn, &chat.items);
    let mut before = None;
    for item in &chat.items {
        if before.is_none_or(|at| clock.breaks(at, item.at)) {
            rows.push(Row::Day(clock.divider(item.at)));
        }
        before = Some(item.at);
        let speaker = if item.speaker.is_empty() {
            chat.name.as_str()
        } else {
            item.speaker.as_str()
        };
        if failure.is_some() && item.moves_account() {
            continue;
        }
        if let Some(r) = row(&chat.thread, &item.body, item) {
            push(&mut rows, r, speaker);
        }
    }
    if let Some(waiting) = &chat.waiting
        && !chat.items.iter().any(|i| i.id == waiting.id)
        && let Some(card) = asked(&chat.thread, waiting)
    {
        let speaker = if waiting.speaker.is_empty() {
            chat.name.as_str()
        } else {
            waiting.speaker.as_str()
        };
        push(&mut rows, card, speaker);
    }
    for ask in &chat.room_asks {
        if let Some(card) = asked(&ask.session, &ask.item) {
            let speaker = if ask.member.is_empty() {
                chat.name.as_str()
            } else {
                ask.member.as_str()
            };
            push(&mut rows, card, speaker);
        }
    }
    push_tail(chat, failure, &mut rows);
    rows
}

fn push_tail(chat: &Chat, failure: Option<Failure>, rows: &mut Vec<Row>) {
    if !chat.turn.text.is_empty() {
        let streaming = Row::Agent {
            blocks: parse(&chat.turn.text),
            streaming: chat.lane() == Lane::Working,
            mark: None,
        };
        push(rows, streaming, &chat.name);
    }
    if let Some(failure) = failure {
        push(rows, Row::Failed(failure), &chat.name);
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

#[cfg(test)]
mod tests;
