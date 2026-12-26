use crate::api::SkillDraft;

/// A skill's name as the apps show it: `trip-notes` is `Trip notes`.
#[must_use]
pub fn title(name: &str) -> String {
    let words = name.replace('-', " ");
    let mut letters = words.trim().chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// What saving sends for a skill called `old`, with its name as the owner typed it.
#[must_use]
pub fn draft(old: &str, typed: &str, description: &str, body: &str) -> SkillDraft {
    let kept = title(old) == typed.trim();
    SkillDraft {
        name: if kept { old.to_owned() } else { named(typed) },
        description: description.split_whitespace().collect::<Vec<_>>().join(" "),
        body: body.trim_end().to_owned(),
    }
}

fn named(typed: &str) -> String {
    let typed = typed.to_lowercase().replace(['-', '_'], " ");
    typed.split_whitespace().collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_reads_as_words_and_is_saved_as_a_folder_name() {
        assert_eq!(title("trip-notes"), "Trip notes");
        assert_eq!(title(""), "");
        let saved = |old, typed| draft(old, typed, "", "").name;
        assert_eq!(saved("", " Trip  notes "), "trip-notes");
        assert_eq!(saved("trip-notes", "Trip plans"), "trip-plans");
        assert_eq!(saved("a--b-", "A  b"), "a--b-");
        assert_eq!(saved("", "Café?"), "café?");
    }

    #[test]
    fn when_to_use_it_is_one_line_and_the_text_keeps_its_own() {
        let d = draft("", "x", " For\n trips ", "\n1. Pack\n\n2. Go\n\n");
        assert_eq!(
            (d.description.as_str(), d.body.as_str()),
            ("For trips", "\n1. Pack\n\n2. Go")
        );
    }
}
