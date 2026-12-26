use serde::{Deserialize, Serialize};

/// An answer the owner can give from a notification: the card's option, and whether it takes the owner's passkey.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertAnswer {
    /// The option's id.
    pub option: String,
    /// The server wants the owner's passkey with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub face_id: bool,
}

/// The card an alert may be answered with, never with a lasting yes: that is only in the app.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertAsk {
    /// The thread the answer goes to: in a group, the asking bot's own session.
    pub thread: String,
    /// The card's item id: an answer names it, so it never lands on a later card.
    pub item: u64,
    /// Allows it this once.
    pub allow: AlertAnswer,
    /// Refuses it.
    pub deny: AlertAnswer,
}

/// An `alert` event's payload: one notification for a Mac.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alert {
    /// What a newer alert replaces: the chat's id, or [`Alert::card_tag`] for a card, so one card never stands in for another.
    pub tag: String,
    /// The chat it opens (empty: none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub thread: String,
    /// `Chief needs you`.
    pub title: String,
    /// What happened, in one line.
    pub body: String,
    /// It waits for the owner, so it is over once they answered.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waits: bool,
    /// How to answer it from the notification (none: only in the app).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<AlertAsk>,
}

impl Alert {
    /// The tag of card `item` in `session`, shown in `chat` (its group, or the session itself).
    #[must_use]
    pub fn card_tag(chat: &str, session: &str, item: u64) -> String {
        format!("{chat}#{session}#{item}")
    }

    /// The chat an alert tagged `tag` was about.
    #[must_use]
    pub fn chat_of(tag: &str) -> &str {
        tag.split_once('#').map_or(tag, |(chat, _)| chat)
    }
}

/// An `alert-over` event's payload: the card was answered or closed, so its alert goes away.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertOver {
    /// The alert's tag.
    pub tag: String,
}

/// `POST /notifications/here`: the owner uses this Mac now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Here {
    /// It shows alerts, so the phones needn't.
    #[serde(default)]
    pub alerts: bool,
    /// The chat in front of the owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    /// How many milliseconds ago the owner last touched it: of two Macs in use, the later one gets the alerts.
    #[serde(default)]
    pub idle: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cards_tag_is_its_own_and_names_its_chat() {
        let tag = Alert::card_tag("room", "s1", 7);
        assert_ne!(tag, Alert::card_tag("room", "s1", 8));
        assert_ne!(tag, Alert::card_tag("room", "s2", 7));
        assert_eq!(Alert::chat_of(&tag), "room");
        assert_eq!(Alert::chat_of("t1"), "t1");
    }
}
