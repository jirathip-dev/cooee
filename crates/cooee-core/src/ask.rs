//! One persona asking another (`ask_persona`), without the hub: who may be asked, how deep asks may chain, the ask
//! card each outcome draws and the words a reply, the owner's notes and a late reply come back in.

use crate::{
    Body,
    agents::route::{Mode, WhoCanMessage},
};

/// How deep asks may chain: an asked persona may ask one more, no further.
pub const DEPTH: usize = 2;

/// What heads the owner's note in an asked thread; the asker gets it with the reply.
pub const OWNER_NOTE: &str = "[The owner's note; the asker gets it with your reply]:";

/// Why an ask was refused: its code and the words the asking agent reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// `NOT_ALLOWED`, `HAND_OFF`, `DEPTH`, `BUSY`, `OFFLINE` or `TIMEOUT`.
    pub code: &'static str,
    /// Why, in plain words.
    pub why: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.why)
    }
}

fn no(code: &'static str, why: String) -> Refused {
    Refused { code, why }
}

/// The ask card in the asker's thread: `target` (named `name`) asked `message`, in thread `thread`, with `outcome`.
#[must_use]
pub fn card((target, name, message): (&str, &str, &str), thread: &str, outcome: &str) -> Body {
    Body::Ask {
        persona: target.to_owned(),
        name: name.to_owned(),
        text: message.to_owned(),
        thread: thread.to_owned(),
        outcome: outcome.to_owned(),
        secs: 0,
        note: String::new(),
    }
}

/// Whether `name` (who takes messages from `who`, working in `mode`) may be asked; `chief`: the asker is Chief,
/// `asker`: the asker's persona exists. A `not_allowed` refusal also draws its card.
pub fn may_ask(
    name: &str,
    (who, mode): (WhoCanMessage, Option<Mode>),
    chief: bool,
    asker: bool,
) -> Result<(), Refused> {
    let open = match who {
        WhoCanMessage::Anyone => true,
        WhoCanMessage::Chief => chief,
        WhoCanMessage::Nobody => false,
    };
    if !(open && asker) {
        let why = match who {
            WhoCanMessage::Chief => "only from Chief",
            _ => "from no one",
        };
        return Err(no("NOT_ALLOWED", format!("{name} takes messages {why}")));
    }
    if mode == Some(Mode::HandOff) {
        return Err(no(
            "HAND_OFF",
            format!("{name} works with the owner directly"),
        ));
    }
    Ok(())
}

/// How deep thread `asked_by` sits in a chain of asks, `up` naming each thread's asker (empty: the owner's).
pub fn depth(asked_by: &str, up: impl Fn(&str) -> String) -> usize {
    let (mut depth, mut at) = (0, asked_by.to_owned());
    while !at.is_empty() {
        depth += 1;
        at = up(&at);
    }
    depth
}

/// Refuses an ask from a thread `depth` deep.
#[cfg(test)]
fn deep(depth: usize) -> Result<(), Refused> {
    if depth >= DEPTH {
        return Err(no(
            "DEPTH",
            "an asked persona may ask one more, no further".to_owned(),
        ));
    }
    Ok(())
}

/// The refusal while thread `id` already waits for that persona.
#[must_use]
pub fn busy() -> Refused {
    no("BUSY", "still waiting for that persona".to_owned())
}

/// The refusal when `target` can't take the ask.
#[must_use]
pub fn offline(target: &str, e: &str) -> Refused {
    no("OFFLINE", format!("{target} can't take it: {e}"))
}

/// The refusal when no reply came: `stopped` when the asked persona ended without one, else a late reply follows.
#[must_use]
pub fn timeout(target: &str, stopped: bool) -> Refused {
    let why = if stopped {
        format!("{target} stopped without a reply")
    } else {
        format!("no reply from {target} in time; a late reply will follow when ready")
    };
    no("TIMEOUT", why)
}

/// The key one asker's wait for `target` is kept under.
#[must_use]
pub fn key(id: &str, target: &str) -> String {
    format!("{id}>{target}")
}

/// The note in the asked thread once the reply went back to `asker` after `secs`.
#[must_use]
pub fn returned(asker: &str, notes: &str, secs: u64) -> String {
    let with = if notes.is_empty() {
        ""
    } else {
        " with your note"
    };
    format!("returned to {asker}{with} · {secs}s")
}

/// The reply the asker gets: with the owner's `notes` to `name`, when there are any.
#[must_use]
pub fn reply(reply: String, name: &str, notes: &str) -> String {
    if notes.is_empty() {
        reply
    } else {
        format!("{reply}\n\n[The owner's note to {name}: {notes}]")
    }
}

/// The message a late reply from `name` is queued to the asker as.
#[must_use]
pub fn late(name: &str, reply: &str) -> String {
    format!("[Late reply from {name}]: {reply}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_who_a_persona_takes_messages_from_may_ask_it_and_a_hand_off_one_never() {
        let ask = |who, mode, chief, asker| may_ask("Scout", (who, mode), chief, asker);
        assert_eq!(ask(WhoCanMessage::Anyone, None, false, true), Ok(()));
        assert_eq!(ask(WhoCanMessage::Chief, None, true, true), Ok(()));
        let only = ask(WhoCanMessage::Chief, None, false, true).unwrap_err();
        assert_eq!(
            only.to_string(),
            "NOT_ALLOWED: Scout takes messages only from Chief"
        );
        let none = ask(WhoCanMessage::Nobody, None, true, true).unwrap_err();
        assert_eq!(none.why, "Scout takes messages from no one");
        assert_eq!(
            ask(WhoCanMessage::Anyone, None, false, false)
                .unwrap_err()
                .code,
            "NOT_ALLOWED"
        );
        let hand = ask(WhoCanMessage::Anyone, Some(Mode::HandOff), false, true).unwrap_err();
        assert_eq!(
            hand.to_string(),
            "HAND_OFF: Scout works with the owner directly"
        );
        assert_eq!(
            ask(WhoCanMessage::Anyone, Some(Mode::Delegate), false, true),
            Ok(())
        );
    }

    #[test]
    fn asks_chain_one_deep_and_replies_carry_the_owners_notes() {
        let up = |t: &str| {
            if t == "b" {
                "a".to_owned()
            } else {
                String::new()
            }
        };
        assert_eq!((depth("", up), depth("a", up), depth("b", up)), (0, 1, 2));
        assert_eq!(deep(1), Ok(()));
        assert_eq!(deep(2).unwrap_err().code, "DEPTH");
        assert_eq!(key("t1", "scout"), "t1>scout");
        assert_eq!(returned("Ada", "", 3), "returned to Ada · 3s");
        assert_eq!(
            returned("Ada", "x", 3),
            "returned to Ada with your note · 3s"
        );
        assert_eq!(reply("ok".into(), "Scout", ""), "ok");
        assert_eq!(
            reply("ok".into(), "Scout", "be brief"),
            "ok\n\n[The owner's note to Scout: be brief]"
        );
        assert_eq!(late("Scout", "done"), "[Late reply from Scout]: done");
        assert!(
            timeout("scout", true)
                .why
                .contains("stopped without a reply")
        );
        assert!(
            timeout("scout", false)
                .why
                .contains("a late reply will follow")
        );
        assert_eq!(busy().code, "BUSY");
        assert_eq!(
            offline("scout", "gone").to_string(),
            "OFFLINE: scout can't take it: gone"
        );
        let Body::Ask {
            outcome, thread, ..
        } = card(("scout", "Scout", "hi"), "x", "asking")
        else {
            panic!("not an ask card");
        };
        assert_eq!((outcome.as_str(), thread.as_str()), ("asking", "x"));
    }
}
