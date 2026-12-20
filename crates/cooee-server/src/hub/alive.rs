//! A chat's live extras (legacy `screens/chat/alive.rs` and `pill.rs`, typed): the working row, the toast the
//! newest item plays, the state row, reactions' tallies and the persona's skills.

#[cfg(test)]
use cooee_core::api::Tally;
use cooee_core::{
    Body, Chat, Item, Thread, agents,
    api::{Activity, Alive, Feel, Haptic, Slice, StateRow},
    skills,
};

use super::{Hub, HubError};

const WINDOW: usize = 50;

/// The working row while a turn runs or its text streams.
#[must_use]
pub fn status(slice: &Slice, since: Option<u64>) -> Option<Activity> {
    let turn = &slice.turn;
    let running = matches!(turn.state.as_str(), "working" | "connecting" | "blocked");
    if !running && turn.text.is_empty() {
        return None;
    }
    let phrase = turn.doing.clone();
    Some(Activity {
        phrase: phrase.unwrap_or_else(|| Chat::THINKING.to_owned()),
        since,
    })
}

/// The reactions on `items`, one tally per emoji in the order first seen.
#[cfg(test)]
pub(crate) fn tally<'a>(items: impl Iterator<Item = &'a Item>) -> Vec<Tally> {
    let mut out: Vec<Tally> = vec![];
    for r in items.flat_map(|i| &i.reactions) {
        let mine = r.by == Item::OWNER;
        match out.iter_mut().find(|o| o.emoji == r.emoji) {
            Some(o) => {
                o.count = o.count.saturating_add(1);
                o.mine |= mine;
            }
            None => out.push(Tally {
                emoji: r.emoji.clone(),
                count: 1,
                mine,
            }),
        }
    }
    out
}

fn toast(id: String, title: String, haptic: Haptic) -> Feel {
    Feel { id, title, haptic }
}

/// The toast the newest item of `slice` plays in thread `meta`: a reaction, a send, an answer or a hatch.
pub fn feel(meta: &Thread, slice: &Slice, name: &dyn Fn(&str) -> String) -> Option<Feel> {
    let last = slice.items.last()?;
    let reacted = last.reactions.last().map(|r| {
        let who = if r.by == Item::OWNER {
            "You".to_owned()
        } else {
            name(&r.by)
        };
        let id = format!("feel-r{}-{}", last.id, last.reactions.len());
        toast(id, format!("{who} reacted {}", r.emoji), Haptic::Light)
    });
    let replies = slice
        .items
        .iter()
        .filter(|i| matches!(i.body, Body::Agent { .. }));
    let first = slice.skipped_before == 0 && replies.count() == 1;
    let id = |key: &str| format!("feel-{key}{}", last.id);
    match &last.body {
        _ if reacted.is_some() => reacted,
        Body::You { .. } => Some(toast(id("s"), "Sent".to_owned(), Haptic::Light)),
        Body::Approval { tapped, chosen, .. } if tapped.is_some() || chosen.is_some() => {
            Some(toast(id("a"), "Answered".to_owned(), Haptic::Success))
        }
        Body::Agent { .. } if meta.setup && first => {
            let who = name(&last.speaker);
            Some(toast(id("h"), format!("{who} hatched"), Haptic::Heavy))
        }
        _ => None,
    }
}

/// The turn's state row: not connected, failed, limited or ended; none while it runs or is done.
#[must_use]
pub fn state(slice: &Slice) -> Option<StateRow> {
    let turn = &slice.turn;
    let title = match turn.state.as_str() {
        "unconnected" => "Not connected",
        "error" => {
            let title = turn
                .note
                .as_ref()
                .map_or_else(|| "Failed".to_owned(), |n| format!("Failed · {n}"));
            let note = None;
            return Some(StateRow {
                title,
                note,
                failed: true,
            });
        }
        "limited" => "Limited",
        "ended" => "Ended",
        _ => return None,
    };
    let (title, note) = (title.to_owned(), turn.note.clone());
    Some(StateRow {
        title,
        note,
        failed: false,
    })
}

impl Hub {
    /// The skills of thread `meta`'s persona, by name: the composer's + menu.
    #[must_use]
    pub(crate) fn skills_of(&self, meta: &Thread) -> Vec<String> {
        let home = self
            .config_dir()
            .and_then(|c| agents::home(c, &meta.profile).ok());
        let listed = home.and_then(|h| skills::folder(&h).list().ok());
        let all = listed.map_or_else(Vec::new, |l| l.skills);
        all.into_iter().map(|s| s.name.to_string()).collect()
    }

    /// What thread `id`'s chat shows besides its items, over its newest items.
    pub fn alive(&self, id: &str) -> Result<Alive, HubError> {
        let (meta, _) = self.thread(id)?;
        let slice = self.slice(id, None, WINDOW, 0)?;
        let personas = self.personas();
        let name = |speaker: &str| {
            let who = if speaker.is_empty() {
                &meta.profile
            } else {
                speaker
            };
            let persona = personas.iter().find(|p| p.id == *who);
            persona.map_or_else(|| meta.agent.clone(), |p| p.name.clone())
        };
        let since = slice.items.iter().rev().find_map(|i| match i.body {
            Body::You { .. } => Some(i.at),
            _ => None,
        });
        Ok(Alive {
            status: status(&slice, since),
            feel: feel(&meta, &slice, &name),
            state: state(&slice),
            skills: self.skills_of(&meta),
        })
    }
}

#[cfg(test)]
mod tests;
