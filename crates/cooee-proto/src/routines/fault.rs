use std::fmt;

use crate::api::{RoutineFault, RoutineField};

impl RoutineField {
    const CODES: [(&str, Self); 12] = [
        ("BAD_NAME", Self::Name),
        ("BAD_EVENT", Self::Event),
        ("BAD_SCHEDULE", Self::Repeat),
        ("BAD_TIME", Self::Time),
        ("BAD_DAYS", Self::Days),
        ("BAD_DATE", Self::Date),
        ("BAD_REPO", Self::Repo),
        ("BAD_EVENTS", Self::Events),
        ("BAD_PROMPT", Self::Prompt),
        ("BAD_GITHUB", Self::Repo),
        ("BAD_TRIGGER", Self::Event),
        ("NO_HOOKS", Self::Event),
    ];

    /// A fault in this field.
    #[must_use]
    pub fn fault(self, why: impl Into<String>) -> RoutineFault {
        RoutineFault {
            field: Some(self),
            why: why.into(),
        }
    }
}

fn sentence(said: &str) -> String {
    let said = said.trim();
    let mut chars = said.chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string());
    let stop = if said.ends_with(['.', '!', '?']) {
        ""
    } else {
        "."
    };
    format!("{}{}{stop}", first.unwrap_or_default(), chars.as_str())
}

impl RoutineFault {
    /// What a refusal `text` says: its code's field, and its words as a sentence.
    #[must_use]
    pub fn read(text: &str) -> Self {
        let code = |c: &str| !c.is_empty() && c.chars().all(|c| c.is_ascii_uppercase() || c == '_');
        let (field, why) = match text.split_once(": ").filter(|(c, _)| code(c)) {
            Some((c, why)) => (RoutineField::CODES.iter().find(|(k, _)| *k == c), why),
            None => (None, text),
        };
        Self {
            field: field.map(|(_, f)| *f),
            why: sentence(why),
        }
    }
}

impl fmt::Display for RoutineFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut codes = RoutineField::CODES.iter();
        match codes.find(|(_, field)| Some(*field) == self.field) {
            Some((code, _)) => write!(f, "{code}: {}", self.why),
            None => f.write_str(&self.why),
        }
    }
}
