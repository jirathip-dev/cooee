use cooee_core::{
    Body, Card, Change, Chat, Item, Thread,
    api::{Alert, AlertAnswer, AlertAsk},
    plain,
};
use serde::Serialize;

/// One notification: a line about a thread; tapping it opens `url`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    /// Who it is about: `Chief needs you`, `Trip · Ada couldn’t reply`.
    pub title: String,
    /// What happened, one line.
    pub body: String,
    /// The thread's id.
    pub tag: String,
    /// The thread's page.
    pub url: String,
    /// The item it is about.
    pub item: u64,
    /// What the owner may type back from the notification.
    #[serde(skip_serializing_if = "Category::is_open")]
    pub category: Category,
    /// How it interrupts (#914).
    #[serde(skip)]
    pub level: Level,
    /// The card it is about, which has an alert of its own on a Mac.
    #[serde(skip)]
    pub ask: Option<Asks>,
}

/// The card a note is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asks {
    /// The bot's own session.
    pub session: String,
    /// The card's item id.
    pub item: u64,
    /// The one-time yes and the one-time no it offers; none unless they name one request and the note's body says all it asks.
    pub answers: Option<(AlertAnswer, AlertAnswer)>,
}

const LINE: usize = 120;

fn cut(line: &str) -> String {
    if line.chars().count() <= LINE {
        return line.to_owned();
    }
    line.chars().take(LINE - 1).chain(['…']).collect()
}

/// How a push interrupts on iOS (#914): a routine result arrives silently, an approval breaks through Focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs, reason = "the enum's line names each variant")]
pub enum Level {
    Passive,
    Active,
    TimeSensitive,
}

impl Level {
    /// APNs' `interruption-level` for it.
    #[must_use]
    pub const fn apns(self) -> &'static str {
        match self {
            Self::Passive => "passive",
            Self::Active => "active",
            Self::TimeSensitive => "time-sensitive",
        }
    }
}

/// What a phone's notification lets the owner do: only open the chat, allow or deny, only deny with a text (#351), or reply (#913). It can't prove a passkey, so an Allow that needs one is left to the chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[allow(missing_docs, reason = "the enum's line names each variant")]
pub enum Category {
    Open,
    Approval,
    Deny,
    Reply,
}

impl Category {
    /// The app's notification category id, none for [`Category::Open`].
    #[must_use]
    pub const fn id(self) -> Option<&'static str> {
        match self {
            Self::Open => None,
            Self::Approval => Some("approval"),
            Self::Deny => Some("deny"),
            Self::Reply => Some("reply"),
        }
    }

    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if passes a reference"
    )]
    const fn is_open(&self) -> bool {
        matches!(self, Self::Open)
    }
}

fn titled(key: &str, who: &str) -> String {
    match key {
        "needs" => format!("{who} needs you"),
        "fail" => format!("{who} couldn’t reply"),
        _ => who.to_owned(),
    }
}

const fn unseen(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
        )
        || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

fn asks_for(tool: &str, card: &Card) -> (String, bool) {
    match card.request.as_deref() {
        None => (tool.to_owned(), false),
        Some(a) if a.brief.line.is_empty() => (tool.to_owned(), false),
        Some(a) => (a.brief.line.clone(), a.answerable()),
    }
}

fn answers(item: &Item) -> Option<(AlertAnswer, AlertAnswer)> {
    let Body::Approval {
        tool,
        options,
        card,
        ..
    } = &item.body
    else {
        return None;
    };
    let (line, whole) = asks_for(tool, card);
    if !whole || cut(&line) != line || line.contains(unseen) {
        return None;
    }
    let answer = |option: &str| AlertAnswer {
        option: option.to_owned(),
        face_id: item.proof(option).is_some(),
    };
    let allow = options.iter().find(|o| o.kind == "allow_once")?;
    let deny = item.sayable().filter(|o| o.kind == "reject_once")?;
    Some((answer(&allow.id), answer(&deny.id)))
}

fn on_phone(item: &Item, answers: Option<&(AlertAnswer, AlertAnswer)>) -> Category {
    let named = matches!(&item.body, Body::Approval { card, .. } if card.request_id().is_some());
    match answers {
        _ if !named || item.sayable().is_none() => Category::Open,
        Some((allow, _)) if !allow.face_id => Category::Approval,
        _ => Category::Deny,
    }
}

impl Note {
    /// `thread`'s note of `key` (`needs`, `done`, `fail`) about `who` and item `item`: its body is `line`.
    #[must_use]
    pub fn new(thread: &Thread, (key, who, line): (&str, &str, &str), item: u64) -> Self {
        Self {
            title: titled(key, who),
            body: cut(line),
            tag: thread.id.clone(),
            url: format!("/t/{}", thread.id),
            item,
            category: if key == "done" {
                Category::Reply
            } else {
                Category::Open
            },
            level: if key == "needs" {
                Level::TimeSensitive
            } else {
                Level::Active
            },
            ask: None,
        }
    }

    #[must_use]
    pub fn in_room(self, room: &Thread, item: u64) -> Self {
        Self {
            title: format!("{} · {}", room.title, self.title),
            tag: room.id.clone(),
            url: format!("/t/{}", room.id),
            item,
            ..self
        }
    }

    /// The chat it opens.
    #[must_use]
    pub fn thread(&self) -> Option<&str> {
        self.url.strip_prefix("/t/")
    }

    /// It as a Mac shows it.
    #[must_use]
    pub fn alert(&self) -> Alert {
        let card = self.ask.as_ref();
        let tag = card.map(|c| Alert::card_tag(&self.tag, &c.session, c.item));
        Alert {
            tag: tag.unwrap_or_else(|| self.tag.clone()),
            thread: self.thread().unwrap_or_default().to_owned(),
            title: self.title.clone(),
            body: self.body.clone(),
            waits: self.level == Level::TimeSensitive,
            ask: card.and_then(|c| {
                let (allow, deny) = c.answers.clone()?;
                Some(AlertAsk {
                    thread: c.session.clone(),
                    item: c.item,
                    allow,
                    deny,
                })
            }),
        }
    }
}

/// The note for `change` in `thread`, whose bot is `who`: an approval, a finished turn or an error, none while muted at `now`. A group tells of its bots' turns itself, so a group bot's own session has only approvals.
#[must_use]
pub fn note(
    thread: &Thread,
    chat: &Chat,
    change: &Change,
    was: &str,
    who: impl FnOnce() -> String,
    now: u64,
) -> Option<Note> {
    if thread.muted_at(now) {
        return None;
    }
    let last = chat.items.last().map_or(0, |i| i.id);
    let (key, line, item) = match change {
        Change::Item(i) => match &i.body {
            Body::Approval { tool, card, .. } if i.waits() => {
                ("needs", asks_for(tool, card).0, i.id)
            }
            _ => return None,
        },
        Change::State(t) if t.state == was => return None,
        Change::State(t)
            if t.state == "done" && thread.routine.is_none() && thread.room.is_empty() =>
        {
            let reply = chat.items.iter().rev().find_map(|i| match &i.body {
                Body::Agent { text, .. } => plain(text)
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .map(str::to_owned),
                _ => None,
            });
            (
                "done",
                reply.unwrap_or_else(|| "the turn ended".to_owned()),
                last,
            )
        }
        Change::State(t) if t.state == "error" && thread.room.is_empty() => (
            "fail",
            t.note.as_deref().unwrap_or("the agent failed").to_owned(),
            last,
        ),
        Change::State(_) | Change::Text(_) => return None,
    };
    let mut note = Note::new(thread, (key, &who(), &line), item);
    if let Change::Item(i) = change {
        let answers = answers(i);
        note.category = on_phone(i, answers.as_ref());
        note.ask = Some(Asks {
            session: thread.id.clone(),
            item: i.id,
            answers,
        });
    }
    Some(note)
}

#[cfg(test)]
pub(super) mod tests;
