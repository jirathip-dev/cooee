use cooee_core::{Body, Change, Chat, Thread, plain};
use serde::Serialize;

/// One notification: a line about a thread; tapping it opens `url`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    /// The thread's title.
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

/// What a notification lets the owner type back: nothing, a denial's text (#351) or a reply (#913).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[allow(missing_docs, reason = "the enum's line names each variant")]
pub enum Category {
    Open,
    Approval,
    Reply,
}

impl Category {
    /// The app's notification category id, none for [`Category::Open`].
    #[must_use]
    pub const fn id(self) -> Option<&'static str> {
        match self {
            Self::Open => None,
            Self::Approval => Some("approval"),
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

fn word(key: &str) -> &str {
    match key {
        "needs" => "needs you",
        "fail" => "didn't work",
        k => k,
    }
}

impl Note {
    /// `thread`'s note of `key` (`needs`, `done`, `fail`): its word, then `who: line`, about item `item`.
    #[must_use]
    pub fn new(thread: &Thread, (key, who, line): (&str, &str, &str), item: u64) -> Self {
        Self {
            title: thread.title.clone(),
            body: format!("{} · {who}: {line}", word(key))
                .chars()
                .take(120)
                .collect(),
            tag: thread.id.clone(),
            url: format!("/t/{}", thread.id),
            item,
            category: Category::Open,
            level: if key == "needs" {
                Level::TimeSensitive
            } else {
                Level::Active
            },
        }
    }

    #[must_use]
    pub fn in_room(self, room: &Thread, name: &str, item: u64) -> Self {
        Self {
            title: format!("{} · {name}", room.title),
            tag: room.id.clone(),
            url: format!("/t/{}", room.id),
            item,
            ..self
        }
    }
}

/// The push for `change` in `thread`: an approval, an unwatched finished turn or an error, none while muted at `now`.
#[must_use]
pub fn note(
    thread: &Thread,
    chat: &Chat,
    change: &Change,
    was: &str,
    watched: bool,
    now: u64,
) -> Option<Note> {
    if thread.muted_at(now) {
        return None;
    }
    let last = chat.items.last().map_or(0, |i| i.id);
    let say = matches!(change, Change::Item(i) if i.sayable().is_some());
    let (key, line, item) = match change {
        Change::Item(i) => match &i.body {
            Body::Approval {
                tool,
                tapped: None,
                chosen: None,
                ..
            } => ("needs", tool.clone(), i.id),
            _ => return None,
        },
        Change::State(t) if t.state == was => return None,
        Change::State(t)
            if t.state == "done"
                && !watched
                && thread.routine.is_none()
                && thread.room.is_empty() =>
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
        Change::State(t) if t.state == "error" => (
            "fail",
            t.note.as_deref().unwrap_or("the agent failed").to_owned(),
            last,
        ),
        Change::State(_) | Change::Text(_) => return None,
    };
    let note = Note::new(thread, (key, &thread.agent, &line), item);
    let category = match key {
        "done" => Category::Reply,
        _ if say => Category::Approval,
        _ => Category::Open,
    };
    Some(Note { category, ..note })
}

#[cfg(test)]
pub(super) mod tests;
