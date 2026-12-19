//! Core domain types and runtime for Cooee (Ardia architecture).

use serde::{Deserialize, Serialize};

/// Species identifiers for Cooee's procedural 3D birds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BirdSpecies {
    Galah,
    Budgie,
    Cockatoo,
    Wren,
    Kookaburra,
    Magpie,
    Rosella,
    Lorikeet,
}

/// Live activity state rendered by a persona's 3D bird and row status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BirdMood {
    Idle,
    Thinking,
    Working,
    Speaking,
    NeedsYou,
    Sleeping,
}

/// Typed interactive card emitted into a chat thread (replaces legacy `blocks`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatCard {
    Choice {
        id: String,
        prompt: String,
        options: Vec<ChoiceOption>,
    },
    Approval {
        id: String,
        summary: String,
        command: String,
        requires_face_id: bool,
    },
    Secret {
        id: String,
        label: String,
        target: String,
    },
    Config {
        id: String,
        title: String,
        fields: Vec<ConfigField>,
    },
}

/// One selectable option inside a [`ChatCard::Choice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoiceOption {
    pub id: String,
    pub label: String,
    pub recommended: bool,
}

/// One typed setting field inside a [`ChatCard::Config`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigField {
    pub key: String,
    pub label: String,
    pub value: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_card_choice_round_trips_json() -> Result<(), serde_json::Error> {
        let card = ChatCard::Choice {
            id: "ask-1".to_owned(),
            prompt: "Allow access to sec.gov?".to_owned(),
            options: vec![
                ChoiceOption {
                    id: "once".to_owned(),
                    label: "Allow once".to_owned(),
                    recommended: true,
                },
                ChoiceOption {
                    id: "deny".to_owned(),
                    label: "Deny".to_owned(),
                    recommended: false,
                },
            ],
        };
        let encoded = serde_json::to_string(&card)?;
        let decoded: ChatCard = serde_json::from_str(&encoded)?;
        assert_eq!(card, decoded);
        Ok(())
    }
}
