use crate::shed_proto::ApprovalOption;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use serde_json::{Map, Value};

use super::Card;
use crate::action::Kind;

/// One row of a thread, as stored and as the page draws it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Item {
    /// Counts up from 1 per thread.
    pub id: u64,
    /// When it was made, in Unix milliseconds.
    pub at: u64,
    /// The shed event that last changed it (0 for the owner's own messages).
    #[serde(default)]
    pub seq: u64,
    /// Who said it in a room (#154): `owner` or a member's persona id; empty outside rooms.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub speaker: String,
    /// What it is.
    #[serde(flatten, deserialize_with = "body")]
    pub body: Body,
    /// The emoji reactions on it, oldest first (#1271).
    #[serde(default)]
    pub reactions: Vec<Reacted>,
}

/// One reaction on an [`Item`]: who reacted (`owner` or a persona id) and with which emoji.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reacted {
    /// `owner`, or the persona that reacted.
    pub by: String,
    /// The emoji.
    pub emoji: String,
}

/// How the owner's message was sent, when not typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    Voice,
}

/// What an [`Item`] holds; `kind` names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Body {
    You {
        text: String,
        random_id: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        files: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        routine: Option<crate::routines::Mark>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        via: Option<Via>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        aside: bool,
    },
    Agent {
        text: String,
        stop_reason: String,
    },
    Tool {
        call: String,
        #[serde(rename = "title")]
        subject: String,
        #[serde(default)]
        action: Kind,
        status: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ended: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ruled: Option<String>,
    },
    Approval {
        tool: String,
        options: Vec<ApprovalOption>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tapped: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chosen: Option<String>,
        #[serde(flatten)]
        card: Card,
    },
    Plan {
        entries: Vec<Value>,
    },
    Link {
        text: String,
        thread: String,
        title: String,
        #[serde(default)]
        out: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<u64>,
    },
    Ask {
        persona: String,
        name: String,
        text: String,
        thread: String,
        outcome: String,
        #[serde(default)]
        secs: u64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    Routine {
        routine: String,
        name: String,
        when: String,
        place: String,
    },
    #[expect(
        missing_docs,
        reason = "#776: show::Reply is the persona's card as read"
    )]
    Card(crate::agents::show::Reply),
    #[expect(missing_docs, reason = "SentFile says what it is")]
    File(super::SentFile),
    #[serde(alias = "handoff", alias = "frame", alias = "row")]
    Note {
        text: String,
    },
    Ended {
        text: String,
    },
    Fresh {
        summary: String,
    },
    #[expect(missing_docs, reason = "Unknown says what it is")]
    #[serde(untagged)]
    Unknown(Unknown),
}

fn body<'de, D: Deserializer<'de>>(d: D) -> Result<Body, D::Error> {
    let sent = Value::Object(Map::deserialize(d)?);
    let body = Body::deserialize(&sent).map_err(D::Error::custom)?;
    let card = sent.get("card").filter(|c| !c.is_null());
    if let (Body::Approval { .. }, Some(card)) = (&body, card)
        && !super::ChatCard::drawn_by(&body, card)
    {
        let kept = Unknown::deserialize(sent).map_err(D::Error::custom)?;
        return Ok(Body::Unknown(kept));
    }
    Ok(body)
}

/// A body this version can't read (a newer kind, or a newer shape of one it knows), kept whole so it is stored and sent on unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Unknown {
    /// Its kind.
    pub kind: String,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

impl Unknown {
    /// The line shown in its place.
    pub const LINE: &str = "Update Cooee to see this";

    /// Whether the newer server that sent it says it waits on the owner.
    #[must_use]
    pub fn waits(&self) -> bool {
        self.rest.get("waits") == Some(&Value::Bool(true))
    }

    /// Whether it asks the owner something, answered or not.
    #[must_use]
    pub fn asks(&self) -> bool {
        self.rest.contains_key("waits")
    }

    /// Whether it is a question of the agent itself, which ends with its turn; one with a `form` is cooee's own.
    #[must_use]
    pub fn by_agent(&self) -> bool {
        self.asks() && self.rest.get("form").is_none_or(Value::is_null)
    }

    /// Stops it waiting, for the reason `line` gives.
    pub fn close(&mut self, line: &str) {
        self.rest.insert("waits".to_owned(), false.into());
        self.rest.insert("line".to_owned(), line.into());
        if let Some(waits) = self.rest.get_mut("card").and_then(|c| c.get_mut("waits")) {
            *waits = false.into();
        }
    }
}

impl Serialize for Item {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Wire<'a> {
            id: u64,
            at: u64,
            seq: u64,
            #[serde(skip_serializing_if = "str::is_empty")]
            speaker: &'a str,
            #[serde(flatten)]
            body: &'a Body,
            #[serde(skip_serializing_if = "Option::is_none")]
            card: Option<super::ChatCard>,
            #[serde(skip_serializing_if = "std::ops::Not::not")]
            waits: bool,
            #[serde(skip_serializing_if = "<[_]>::is_empty")]
            reactions: &'a [Reacted],
        }
        Wire {
            id: self.id,
            at: self.at,
            seq: self.seq,
            speaker: &self.speaker,
            body: &self.body,
            card: super::ChatCard::asked(self),
            waits: self.waits(),
            reactions: &self.reactions,
        }
        .serialize(s)
    }
}

impl Item {
    /// Who a reaction is by when the owner reacts (#1271).
    pub const OWNER: &str = "owner";

    /// Each emoji on it once, and whether the owner gave it.
    #[must_use]
    pub fn given(&self) -> Vec<(String, bool)> {
        let mut given: Vec<(String, bool)> = Vec::new();
        for r in &self.reactions {
            let own = r.by == Self::OWNER;
            match given.iter_mut().find(|(e, _)| *e == r.emoji) {
                Some((_, mine)) => *mine |= own,
                None => given.push((r.emoji.clone(), own)),
            }
        }
        given
    }

    /// The answer that denies an approval with the owner's text as its value (#351).
    pub const SAY: &str = "say";

    /// An approval's deny: the agent's reject-once option, else its reject-always; on cooee's own card, whose options have no kind, the one named a deny.
    #[must_use]
    pub fn deny(&self) -> Option<&ApprovalOption> {
        let Body::Approval { options, card, .. } = &self.body else {
            return None;
        };
        let reject = |kind: &str| options.iter().find(|o| o.kind == kind);
        reject("reject_once")
            .or_else(|| reject("reject_always"))
            .or_else(|| {
                let named = |o: &&ApprovalOption| {
                    o.kind.is_empty() && matches!(o.id.as_str(), "deny" | "decline")
                };
                options.iter().find(named).filter(|_| card.form.is_some())
            })
    }

    /// Shed's own approval (no card form) with a deny that doesn't last (#351): it may be denied with the owner's text.
    #[must_use]
    pub fn sayable(&self) -> Option<&ApprovalOption> {
        let shed = matches!(&self.body, Body::Approval { card, .. } if card.form.is_none());
        self.deny().filter(|o| shed && o.kind != "reject_always")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(v: &Value) -> Item {
        serde_json::from_value(v.clone()).unwrap()
    }

    #[test]
    fn an_unknown_kind_is_kept_whole() {
        let newer = json!({ "id": 3, "at": 5, "seq": 2, "speaker": "ada", "kind": "hologram",
            "beams": [1, { "hue": 2 }], "card": { "kind": "map" } });
        let read = item(&newer);
        assert!(matches!(&read.body, Body::Unknown(u) if u.kind == "hologram"));
        assert_eq!((read.id, read.speaker.as_str()), (3, "ada"));
        assert_eq!(serde_json::to_value(&read).unwrap(), newer);
        let none = json!({ "id": 3, "at": 5 });
        assert!(serde_json::from_value::<Item>(none).is_err());
    }

    #[test]
    fn an_approval_that_draws_a_card_it_does_not_know_is_kept_whole() {
        let newer = json!({ "id": 3, "at": 5, "seq": 2, "kind": "approval", "tool": "Scan",
            "options": [{ "id": "approve", "name": "Approve", "kind": "" }], "form": "retina",
            "detail": "left eye", "waits": true,
            "card": { "kind": "retina", "item": 3, "scan": { "eye": "left" } } });
        let read = item(&newer);
        assert!(matches!(&read.body, Body::Unknown(u) if u.kind == "approval"));
        assert!(read.open() && !read.waits() && read.deny().is_none());
        assert_eq!(serde_json::to_value(&read).unwrap(), newer);
        let mut choice = newer.clone();
        choice["card"] = json!({ "kind": "choice", "question": "Which?", "options": [] });
        assert!(matches!(item(&choice).body, Body::Unknown(_)));
        for form in [
            None,
            Some("run-card"),
            Some("secret"),
            Some("mcp"),
            Some("skill"),
        ] {
            let mut known = newer.clone();
            known["form"] = json!(form);
            known.as_object_mut().unwrap().remove("card");
            let first = item(&known);
            assert!(matches!(first.body, Body::Approval { .. }), "{form:?}");
            assert_eq!(item(&serde_json::to_value(&first).unwrap()), first);
        }
    }

    #[test]
    fn a_newer_card_or_shape_is_unknown_and_one_newer_field_is_ignored() {
        let map = json!({ "id": 1, "at": 1, "kind": "card", "card": { "kind": "map" } });
        assert!(matches!(item(&map).body, Body::Unknown(_)));
        let note = json!({ "id": 1, "at": 1, "kind": "note", "text": "hi", "tone": "calm" });
        let text = "hi".to_owned();
        assert_eq!(item(&note).body, Body::Note { text });
        let table = json!({ "id": 1, "at": 1, "kind": "card", "tone": 1,
            "card": { "kind": "table", "columns": ["a"], "rows": [["1"]], "striped": true } });
        assert!(matches!(item(&table).body, Body::Card(_)));
    }
}
