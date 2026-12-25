use cooee_birds::BirdLook;
use cooee_proto::agents::Role;
use cooee_proto::api::Home;

use crate::shared::clock::Clock;
use crate::shared::lane::Lane;

/// A pinned persona.
#[derive(Debug, Clone, PartialEq)]
pub struct Pinned {
    pub id: String,
    pub name: String,
    pub bird: BirdLook,
    pub chief: bool,
    /// Its busiest chat's lane: how its bird acts.
    pub lane: Lane,
    /// Its open chats hold unseen items.
    pub unread: bool,
    /// Its main chat, to open on a tap.
    pub thread: Option<String>,
}

/// One chat's row.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub thread: String,
    pub name: String,
    pub title: String,
    pub bird: BirdLook,
    pub last: String,
    pub lane: Lane,
    pub time: String,
    pub unread: bool,
}

/// The sidebar.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sidebar {
    pub pinned: Vec<Pinned>,
    pub rows: Vec<Row>,
}

/// What a chat's menu needs to know about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct About {
    pub unread: bool,
    pub muted: bool,
    /// Whether its bot is pinned; none for Chief, who always is, and for a chat with no bot.
    pub pinned: Option<bool>,
    /// Its bot.
    pub bot: Option<String>,
}

impl About {
    /// Chat `thread` of `home` at `now`.
    #[must_use]
    pub fn of(home: &Home, thread: &str, now: u64) -> Option<Self> {
        let chat = home.threads.iter().find(|t| t.id == thread)?;
        let bot = home.personas.iter().find(|p| p.persona.id == chat.persona);
        Some(Self {
            unread: chat.unread,
            muted: chat.muted > now,
            pinned: bot
                .filter(|b| b.persona.role != Role::Chief)
                .map(|b| b.persona.pinned),
            bot: bot.map(|b| b.persona.id.clone()),
        })
    }
}

impl Sidebar {
    /// The sidebar of `home` at `clock`: the pinned personas (Chief first), then the open chats, newest first.
    #[must_use]
    pub fn new(home: &Home, clock: Clock) -> Self {
        let mut open: Vec<_> = home.threads.iter().filter(|t| !t.archived).collect();
        open.sort_by_key(|t| std::cmp::Reverse(t.at.unwrap_or(0)));
        let avatar = |persona: &str| {
            let p = home.personas.iter().find(|p| p.persona.id == persona);
            p.and_then(|p| p.persona.avatar.as_deref())
        };
        let rows = open.iter().map(|t| {
            let key = if t.persona.is_empty() {
                &t.id
            } else {
                &t.persona
            };
            Row {
                thread: t.id.clone(),
                name: if t.persona_name.is_empty() {
                    t.title.clone()
                } else {
                    t.persona_name.clone()
                },
                title: t.title.clone(),
                bird: BirdLook::of(avatar(&t.persona), key),
                last: t.last.clone(),
                lane: Lane::of(&t.state),
                time: t.at.map_or_default(|at| clock.row(at)),
                unread: t.unread,
            }
        });
        let rows: Vec<Row> = rows.collect();
        let mut pinned: Vec<Pinned> = home
            .personas
            .iter()
            .filter(|p| p.persona.pinned || p.persona.role == Role::Chief)
            .map(|p| {
                let mine = rows
                    .iter()
                    .zip(&open)
                    .filter(|(_, t)| t.persona == p.persona.id);
                let lane = mine.clone().map(|(r, _)| r.lane).min_by_key(|l| l.rank());
                let main = (!p.persona.main.is_empty()).then(|| p.persona.main.clone());
                Pinned {
                    id: p.persona.id.clone(),
                    name: p.persona.name.clone(),
                    bird: BirdLook::of(p.persona.avatar.as_deref(), &p.persona.id),
                    chief: p.persona.role == Role::Chief,
                    lane: lane.unwrap_or(Lane::Idle),
                    unread: p.unread > 0,
                    thread: main.or_else(|| mine.map(|(r, _)| r.thread.clone()).next()),
                }
            })
            .collect();
        pinned.sort_by_key(|p| !p.chief);
        Self { pinned, rows }
    }
}

#[cfg(test)]
mod tests;
