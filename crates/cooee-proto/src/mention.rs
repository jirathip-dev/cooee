use std::ops::Range;

fn word(c: char) -> bool {
    c.is_alphanumeric() || "-_".contains(c)
}

/// Each `@name` in `text`: where it is, and its key (`mention_key`).
pub fn mentions(text: &str) -> impl Iterator<Item = (Range<usize>, String)> {
    text.match_indices('@').filter_map(|(at, _)| {
        let (before, name) = (text.get(..at)?, text.get(at + 1..)?);
        if before
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
        {
            return None;
        }
        let name = name.split(|c| !word(c)).next()?;
        (!name.is_empty()).then(|| (at..at + 1 + name.len(), mention_key(name)))
    })
}

/// How `@name` is compared: without spaces or capitals.
#[must_use]
pub fn mention_key(name: &str) -> String {
    name.replace(' ', "").to_lowercase()
}

/// What to write after `@` for the bot `id` called `name`: its name without spaces, or its id when the name has other marks.
#[must_use]
pub fn mention_handle(id: &str, name: &str) -> String {
    let short = name.replace(' ', "");
    if !short.is_empty() && short.chars().all(word) {
        short
    } else {
        id.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mention_is_an_at_and_a_name_outside_a_word() {
        let text = "@Planner, ask @account-1. Not me@home or @ alone";
        let found: Vec<_> = mentions(text)
            .map(|(at, key)| (text.get(at).unwrap(), key))
            .collect();
        let want = [("@Planner", "planner"), ("@account-1", "account-1")];
        assert_eq!(found, want.map(|(at, key)| (at, key.to_owned())));
    }

    #[test]
    fn every_bot_can_be_named() {
        for (id, name) in [
            ("a", "Account Manager"),
            ("b", "Dr. Bird"),
            ("c", "สมชาย"),
            ("e", "น้อย"),
            ("d", ""),
        ] {
            let said = format!("@{} hello", mention_handle(id, name));
            let (_, key) = mentions(&said).next().unwrap();
            assert!(key == id || key == mention_key(name), "{said}");
        }
        assert_eq!(mention_handle("a", "Account Manager"), "AccountManager");
        assert_eq!(mention_handle("b", "Dr. Bird"), "b");
    }
}
