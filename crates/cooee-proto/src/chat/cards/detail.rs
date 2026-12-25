use super::ChatCard;

/// A line under a card's title: words, or text to show exactly as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detail {
    Say(String),
    Code(String),
}

impl ChatCard {
    /// What it says under its title, in order: why, the exact command or change, then where.
    #[must_use]
    pub fn details(&self) -> Vec<Detail> {
        let say = |text: &Option<String>| text.clone().map(Detail::Say);
        let place =
            |folder: &Option<String>| folder.as_ref().map(|f| Detail::Say(format!("In {f}")));
        let touches = |paths: &[String]| {
            (!paths.is_empty()).then(|| Detail::Say(format!("Touches {}", paths.join(", "))))
        };
        let code = |text: &str| (!text.is_empty()).then(|| Detail::Code(text.to_owned()));
        let all = match self {
            ChatCard::Approval {
                persona,
                folder,
                why,
                paths,
                outside,
                detail,
                ..
            } => vec![
                persona
                    .as_ref()
                    .map(|p| Detail::Say(p.sentence.clone()))
                    .or_else(|| say(why)),
                code(detail.as_deref().unwrap_or_default()),
                place(folder),
                touches(paths),
                outside.then(|| Detail::Say("This is outside its own space.".to_owned())),
            ],
            ChatCard::Run {
                command,
                folder,
                why,
                paths,
                ..
            } => vec![say(why), code(command), place(folder), touches(paths)],
            ChatCard::Secret { name, .. } => vec![
                code(name),
                Some(Detail::Say(
                    "It goes to the app only, never to the bot.".to_owned(),
                )),
            ],
            ChatCard::Config { diff, .. } => vec![code(diff)],
            ChatCard::Proposal { detail, .. } | ChatCard::Thread { detail, .. } => {
                vec![(!detail.is_empty()).then(|| Detail::Say(detail.clone()))]
            }
            _ => Vec::new(),
        };
        all.into_iter().flatten().collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_ask_says_why_then_shows_the_command() {
        let card: ChatCard = serde_json::from_value(json!({ "kind": "approval", "item": 3,
            "title": "Use your Mini?", "options": [], "waits": true, "subject": "Use your Mini?",
            "why": "It needs a file.", "detail": "ls ~/Travel" }))
        .unwrap();
        let shown = [
            Detail::Say("It needs a file.".into()),
            Detail::Code("ls ~/Travel".into()),
        ];
        assert_eq!(card.details(), shown);
    }
}
