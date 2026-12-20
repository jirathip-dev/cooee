#![doc = "A persona's replies as typed cards (#776): its kit, its brief, the one reader and the check of an answer."]

mod act;
mod read;

pub use act::*;
pub use read::*;

use crate::CardKind;

/// The kits' names, in the order a picker offers them.
pub const NAMES: &[&str] = &["show", "ask"];

/// What a persona whose `cards` is unset uses (#854).
pub(crate) const DEFAULT: &str = "show";

pub(crate) const NONE: &str = "none";

/// The cards a persona may send with its `show` tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kit {
    /// Its name, one of [`NAMES`].
    pub name: &'static str,
    /// The kinds it sends.
    pub kinds: &'static [CardKind],
}

const KITS: [Kit; 2] = [
    Kit {
        name: "show",
        kinds: &[
            CardKind::Prose,
            CardKind::Choice,
            CardKind::Table,
            CardKind::Chart,
        ],
    },
    Kit {
        name: "ask",
        kinds: &[
            CardKind::Prose,
            CardKind::Choice,
            CardKind::Table,
            CardKind::Chart,
            CardKind::Form,
        ],
    },
];

const LEAD: &str = "You may answer the owner with a card as well as text: call cooee's `show` tool, whose argument \
is the JSON object the text below calls your card. If it refuses, fix what it lists and call it once more. The \
owner's answer to your card comes as your next message. Use cards for choices and comparisons: a choice of 2 to \
4 options is a card (a question, then its options, the recommended one first) the owner taps; a comparison is a \
table. Everything else stays text.";

const SHAPES: [(CardKind, &str); 5] = [
    (CardKind::Prose, r#"{"kind": "prose", "markdown": "…"}"#),
    (
        CardKind::Choice,
        r#"{"kind": "choice", "question": "…", "options": [{"value": "a", "label": "…"}], "recommended": "a", "other": "Revise…"} (2 to 4 options; recommended and other optional)"#,
    ),
    (
        CardKind::Table,
        r#"{"kind": "table", "title": "…", "columns": ["…"], "rows": [["…"]]} (a cell per column)"#,
    ),
    (
        CardKind::Chart,
        r#"{"kind": "chart", "title": "…", "chart": "bar|line|pie", "x": ["…"], "series": [{"name": "…", "values": [1.0]}]} (a value per x label)"#,
    ),
    (
        CardKind::Form,
        r#"{"kind": "form", "title": "…", "fields": [{"name": "n", "label": "…", "input": {"type": "text|toggle|picker", "options": ["…"]}}], "submit": "…"} (options for a picker only)"#,
    ),
];

impl Kit {
    /// Whether it sends cards of `kind`.
    #[must_use]
    pub(crate) fn sends(self, kind: CardKind) -> bool {
        self.kinds.contains(&kind)
    }
}

/// The shipped kit `name`.
#[must_use]
pub fn kit(name: &str) -> Option<Kit> {
    KITS.into_iter().find(|k| k.name == name)
}

/// What a persona with `kit` is told of it in its session's brief: cooee's lead, then each card's shape.
#[must_use]
pub fn brief(kit: Kit) -> String {
    let shapes: Vec<&str> = SHAPES
        .iter()
        .filter(|(k, _)| kit.sends(*k))
        .map(|(_, s)| *s)
        .collect();
    format!("{LEAD}\n\nYour card is one of:\n- {}", shapes.join("\n- "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kit_loads_and_only_ask_sends_forms() {
        for name in NAMES {
            let k = kit(name).unwrap_or_else(|| panic!("{name} doesn't load"));
            assert!(
                k.sends(CardKind::Choice) && !k.sends(CardKind::Secret),
                "{name}"
            );
            assert!(brief(k).starts_with(LEAD));
        }
        assert!(kit("ask").unwrap().sends(CardKind::Form));
        assert!(!kit("show").unwrap().sends(CardKind::Form));
        assert!(!brief(kit("show").unwrap()).contains("\"form\""));
        assert_eq!(kit(NONE), None);
    }
}
