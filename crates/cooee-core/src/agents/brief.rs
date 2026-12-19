use std::{fmt::Write as _, fs, path::Path};

use super::{Agent, Style, home, show};
use crate::memory;

/// What a setup chat's brief adds (#270).
pub const SETUP: &str = "This is a setup chat. Interview the owner, one question at a time, about your purpose, \
tone, boundaries and way of working; then write your Character and Instructions with your update_persona tool. \
Here each update is saved at once.";

pub(crate) const ROUTINE: &str = "Your routine (routine.toml): if the owner has no routine of yours yet, offer it once and \
make it with create_routine when they agree.";

/// What a [`Style::Chat`] agent's new session is told after its brief.
pub const PLAIN: &str =
    "Answer short, plain and conversational: summarise, and give the details only when asked.";

/// What a call's utterance (#663) is told before it, unless its persona's `spoken` says otherwise.
pub const SPOKEN: &str = "Spoken reply: answer in one to three short plain sentences, no markdown, lists or code; \
it is read aloud.";
impl Agent {
    /// What its agent gets ahead of a new session's first message: its Character, Instructions, notes, skills' descriptions (#218), never a skill's body, and, in [`Style::Chat`], [`PLAIN`].
    #[must_use]
    pub fn brief(&self, config: Option<&Path>) -> String {
        let config = config.filter(|_| !self.lent);
        let home = config.and_then(|c| home(c, &self.id).ok());
        // A section is its heading and its list, or nothing when the list is empty.
        let section = |head: &str, list: String| {
            if list.is_empty() {
                list
            } else {
                format!("{head}{list}")
            }
        };
        let mut owner = String::new();
        if home.is_some()
            && let Some(c) = config
        {
            for n in memory::owner(c).unwrap_or_default() {
                write!(owner, "\n- [{}] {}", n.id, n.text).ok();
            }
        }
        let mut notes = String::new();
        // #3 (Wave 3) lists the persona's skills here from its skill folder (`shed-skills`).
        let skills = section(
            "Your skills (read one with cooee's skill tool):",
            String::new(),
        );
        if let Some(h) = &home {
            for n in memory::notes(h) {
                write!(notes, "\n- [{}] {}", n.id, n.text).ok();
            }
        }
        let owner = section("About the owner:", owner);
        let notes = section("Your notes (edit them with your remember tool):", notes);
        let routine = home
            .as_ref()
            .and_then(|h| fs::read_to_string(h.path().join("routine.toml")).ok())
            .map_or_default(|t| format!("{ROUTINE}\n```toml\n{}\n```", t.trim()));
        let plain = if self.style == Style::Chat { PLAIN } else { "" };
        let cards = self.kit().map_or_default(show::brief);
        let parts = [
            self.character.trim(),
            self.instructions.trim(),
            &owner,
            &notes,
            &skills,
            &routine,
            plain,
            &cards,
        ];
        let parts = parts.into_iter().filter(|s| !s.is_empty());
        parts.collect::<Vec<_>>().join("\n\n")
    }
}

#[cfg(test)]
mod tests {
    use super::Agent;

    #[test]
    fn a_section_ending_in_a_colon_stays_and_an_empty_list_goes() {
        let a = Agent {
            character: "My timezone:".to_owned(),
            instructions: "Rules:".to_owned(),
            ..Agent::default()
        };
        let brief = a.brief(None);
        assert!(brief.starts_with("My timezone:\n\nRules:"), "{brief}");
        assert!(!brief.contains("About the owner"), "{brief}");
        assert!(!brief.contains("Your notes"), "{brief}");
    }
}
