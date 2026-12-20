//! A chat's fallback card at a usage limit (#76): who else may go on, which of them are capped, and the pick.

use std::iter;

use super::{AUTO, Capped, Seat};
use crate::{Body, Card, Thread, agents::Agent, shed_proto::ApprovalOption};

/// The card form of a fallback card.
pub const FALLBACK: &str = "fallback";

/// The option that waits for the reset instead.
pub const WAIT: &str = "wait";

/// What the next agent is told once a pick switched the chat to it.
pub const GO_ON: &str = "Go on with my last message: the agent before you hit its usage limit.";

/// What a capped `agent` on `account` hit, `resets` as the harness said it: every account on `auto`, else that seat.
#[must_use]
pub fn hit(agent: &str, account: &str, resets: &str) -> String {
    if account == AUTO {
        format!("every {agent} account is limited{}", until(resets))
    } else {
        format!("{} capped{}", seat(agent, account), until(resets))
    }
}

/// The other agents thread `m` may go on with: its persona's own seat then its `fallback`, each agent once, not the one it runs on; none in a room or a chat with no persona.
#[must_use]
pub fn chain(personas: &[Agent], m: &Thread) -> Vec<Seat> {
    if !m.room.is_empty() || m.profile.is_empty() {
        return Vec::new();
    }
    let Some(p) = personas.iter().find(|a| a.id == m.profile) else {
        return Vec::new();
    };
    let head = Seat {
        agent: p.agent.clone(),
        account: p.account.clone(),
    };
    let mut others: Vec<Seat> = Vec::new();
    for s in iter::once(head).chain(p.fallback.iter().cloned()) {
        if s.agent != m.agent && others.iter().all(|o| o.agent != s.agent) {
            others.push(s);
        }
    }
    others
}

/// The fallback card for `hit` over the chain `others`, each marked capped from `all` (the thread's capped seats), then [`WAIT`].
#[must_use]
pub fn card(hit: &str, others: &[Seat], all: &[Capped]) -> Body {
    let (tool, options) = choices(hit, others, all);
    Body::Approval {
        tool,
        options,
        tapped: None,
        chosen: None,
        card: Card {
            form: Some(FALLBACK.to_owned()),
            ..Card::default()
        },
    }
}

fn choices(hit: &str, others: &[Seat], all: &[Capped]) -> (String, Vec<ApprovalOption>) {
    let capped = |s: &Seat| {
        all.iter()
            .find(|c| c.agent == s.agent && s.account.as_ref().is_none_or(|a| *a == c.account))
    };
    let text = match all.first() {
        Some(c) if others.iter().all(|s| capped(s).is_some()) => format!(
            "{hit}: every agent in this chat's chain is capped; {} resets first{}",
            seat(&c.agent, &c.account),
            Some(&c.resets)
                .filter(|r| !r.is_empty())
                .map_or_else(String::new, |r| format!(", {r}"))
        ),
        _ => format!("{hit}, continue on"),
    };
    let mut options: Vec<ApprovalOption> = others
        .iter()
        .map(|s| {
            let id = seat(&s.agent, s.account.as_deref().unwrap_or_default());
            let name = capped(s).map_or_else(
                || id.clone(),
                |c| format!("{id} (capped{})", until(&c.resets)),
            );
            ApprovalOption {
                id,
                name,
                kind: String::new(),
            }
        })
        .collect();
    options.push(ApprovalOption {
        id: WAIT.to_owned(),
        name: WAIT.to_owned(),
        kind: String::new(),
    });
    (text, options)
}

/// The seat option `option` of an open fallback card `body` names; none for [`WAIT`], an answered card, another card or an option it lacks.
#[must_use]
pub fn picked(body: &Body, option: &str) -> Option<Seat> {
    let Body::Approval {
        options,
        tapped: None,
        chosen: None,
        card,
        ..
    } = body
    else {
        return None;
    };
    if card.form.as_deref() != Some(FALLBACK)
        || option == WAIT
        || !options.iter().any(|o| o.id == option)
    {
        return None;
    }
    let (agent, account) = option.split_once(" · ").unwrap_or((option, ""));
    Some(Seat {
        agent: agent.to_owned(),
        account: Some(account.to_owned()).filter(|a| !a.is_empty()),
    })
}

/// # Errors `String` for an option no seat of the chain names; [`WAIT`]'s answer.
pub fn waited(option: &str) -> Result<Option<String>, String> {
    if option == WAIT {
        Ok(Some("waiting for its reset".to_owned()))
    } else {
        Err(format!("no {option} in this chat's chain"))
    }
}

/// Keeps `agent` on `account` among a thread's `capped` seats, once, with its `resets`.
pub fn cap(capped: &mut Vec<Capped>, agent: &str, account: &str, resets: &str) {
    capped.retain(|c| (c.agent.as_str(), c.account.as_str()) != (agent, account));
    capped.push(Capped {
        agent: agent.to_owned(),
        account: account.to_owned(),
        resets: resets.to_owned(),
    });
}

/// Forgets `agent` on `account` among a thread's `capped` seats (it replied): whether it was there.
#[cfg(test)]
pub(crate) fn uncap(capped: &mut Vec<Capped>, agent: &str, account: &str) -> bool {
    let before = capped.len();
    capped.retain(|c| (c.agent.as_str(), c.account.as_str()) != (agent, account));
    capped.len() != before
}

fn seat(agent: &str, account: &str) -> String {
    if account.is_empty() {
        agent.to_owned()
    } else {
        format!("{agent} · {account}")
    }
}

fn until(resets: &str) -> String {
    if resets.is_empty() {
        String::new()
    } else {
        format!(" until {resets}")
    }
}

#[cfg(test)]
mod tests;
