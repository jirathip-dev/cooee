use cooee_proto::api::{self, Alert, codec};
use cooee_proto::shed_proto::{Capabilities, Policy};
use cooee_proto::{Body, Item, Queued, RoomTurn, Turn, Via};
use serde::Deserialize;

use crate::FfiError;

/// One event off a stream (`cooee_proto::api::StreamEvent`).
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum StreamEvent {
    Item { item: ChatItem },
    Text { text: String },
    State { turn: TurnState },
    Queue { queued: Vec<QueuedMessage> },
    RoomAsk { ask: RoomAskEvent },
    RoomTurn { turn: RoomTurn },
    RoomStop { reason: String },
    Reset,
    Changed,
    Alert { alert: Alert },
    AlertOver { tag: String },
}

const NAMES: [&str; 11] = [
    "item",
    "text",
    "state",
    "queue",
    "room-ask",
    "room-turn",
    "room-stop",
    "reset",
    "changed",
    "alert",
    "alert-over",
];

impl StreamEvent {
    /// The event named `name` with data `data`; `None` for a name this client doesn't know.
    pub fn parse(name: &str, data: &str) -> Result<Option<Self>, FfiError> {
        if !NAMES.contains(&name) {
            return Ok(None);
        }
        Ok(Some(Self::from_core(api::StreamEvent::parse(name, data)?)?))
    }

    fn from_core(e: api::StreamEvent) -> Result<Self, FfiError> {
        Ok(match e {
            api::StreamEvent::Item(item) => Self::Item {
                item: ChatItem::new(&item)?,
            },
            api::StreamEvent::Text(t) => Self::Text { text: t.text },
            api::StreamEvent::State(t) => Self::State { turn: t.into() },
            api::StreamEvent::Queue(q) => Self::Queue {
                queued: q.into_iter().map(Into::into).collect(),
            },
            api::StreamEvent::RoomAsk(a) => Self::RoomAsk {
                ask: RoomAskEvent::new(a)?,
            },
            api::StreamEvent::RoomTurn(turn) => Self::RoomTurn { turn },
            api::StreamEvent::RoomStop(s) => Self::RoomStop { reason: s.reason },
            api::StreamEvent::Reset(_) => Self::Reset,
            api::StreamEvent::Changed(_) => Self::Changed,
            api::StreamEvent::Alert(alert) => Self::Alert { alert },
            api::StreamEvent::AlertOver(over) => Self::AlertOver { tag: over.tag },
        })
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "UniFFI hands an exported function owned values"
)]
#[uniffi::export]
/// Parses one SSE event: `None` for a name this client skips.
pub fn parse_stream_event(name: String, data: String) -> Result<Option<StreamEvent>, FfiError> {
    StreamEvent::parse(&name, &data)
}

/// One row of a thread (`cooee_proto::Item`): its place, who said it, its `kind` and text, and the whole item re-encoded through core's codec.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChatItem {
    pub id: u64,
    pub at: u64,
    pub seq: u64,
    /// `owner` or a member's persona id in a room; empty elsewhere.
    pub speaker: String,
    /// `you`, `agent`, `tool`, `approval`, `plan`, `link`, `ask`, `routine`, `note`, `ended`, `fresh`.
    pub kind: String,
    /// The text of a `you` or `agent` item.
    pub text: Option<String>,
    pub reactions: Vec<Reaction>,
    /// What it holds, typed for its view.
    pub body: super::ItemBody,
    /// The item as core decoded it, encoded again: every field core's `Item` knows, not the server's bytes (a field only a newer server sends is dropped).
    pub encoded: String,
}

#[derive(Deserialize)]
struct Kind {
    kind: String,
}

impl ChatItem {
    pub(crate) fn new(item: &Item) -> Result<Self, FfiError> {
        let encoded = codec::encode_text(item)?;
        let Kind { kind } = codec::decode(encoded.as_bytes())?;
        let text = match &item.body {
            Body::You { text, .. } | Body::Agent { text, .. } => Some(text.clone()),
            _ => None,
        };
        Ok(Self {
            id: item.id,
            at: item.at,
            seq: item.seq,
            speaker: item.speaker.clone(),
            kind,
            text,
            reactions: item
                .given()
                .into_iter()
                .map(|(emoji, own)| Reaction { emoji, own })
                .collect(),
            body: super::ItemBody::new(item),
            encoded,
        })
    }
}

/// An emoji on an item, once, and whether the owner gave it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Reaction {
    pub emoji: String,
    pub own: bool,
}

/// The turn in progress (`cooee_proto::Turn`).
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct TurnState {
    /// The reply so far.
    pub text: String,
    /// `working`, `blocked`, `done`, `error`, `limited` or `ended`.
    pub state: String,
    /// The state's note: `limited`'s reset time.
    pub note: Option<String>,
    /// The session's context use, as the agent last reported it.
    pub context: Option<ContextUse>,
    /// What the session's agent supports, as shed reported it; `None` from an older shed.
    pub capabilities: Option<Capabilities>,
    /// The session's effort.
    pub effort: Option<String>,
    /// The session's permission policy, as shed last reported or set it.
    pub policy: Option<Policy>,
}

/// Tokens in context and the window's size.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, uniffi::Record)]
pub struct ContextUse {
    pub used: u64,
    pub size: u64,
}

impl From<Turn> for TurnState {
    fn from(t: Turn) -> Self {
        Self {
            text: t.text,
            state: t.state,
            note: t.note,
            context: t.context.and_then(|c| {
                Some(ContextUse {
                    used: c.used?,
                    size: c.size?,
                })
            }),
            capabilities: t.capabilities,
            effort: t.effort,
            policy: t.policy,
        }
    }
}

/// A message queued behind the turn (`cooee_proto::Queued`).
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct QueuedMessage {
    pub text: String,
    /// The page's id for the send: the item it becomes keeps it.
    pub random_id: String,
    pub files: Vec<String>,
    /// Sent by voice.
    pub voice: bool,
    /// The routine that sent it, by name.
    pub routine: Option<String>,
    /// The approval it denies.
    pub denied: Option<u64>,
    /// The card reply it answers.
    pub acted: Option<u64>,
}

impl From<Queued> for QueuedMessage {
    fn from(q: Queued) -> Self {
        Self {
            text: q.text,
            random_id: q.random_id,
            files: q.files,
            voice: q.via == Some(Via::Voice),
            routine: q.routine.map(|r| r.name),
            denied: q.denied,
            acted: q.acted,
        }
    }
}

/// A room member's ask: the member, its session (where the answer goes) and the approval item.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RoomAskEvent {
    pub member: String,
    pub session: String,
    pub item: ChatItem,
    /// Whether it still waits on the owner, also when this app can't read it.
    pub waits: bool,
}

impl RoomAskEvent {
    pub(super) fn new(a: api::RoomAsk) -> Result<Self, FfiError> {
        Ok(Self {
            waits: a.item.open(),
            item: ChatItem::new(&a.item)?,
            member: a.member,
            session: a.session,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_events_decode_typed_and_unknown_ones_are_skipped() {
        let text = StreamEvent::parse("text", r#"{"text":"hi"}"#).unwrap();
        assert_eq!(text, Some(StreamEvent::Text { text: "hi".into() }));
        assert_eq!(StreamEvent::parse("hello", "{}").unwrap(), None);
        assert!(StreamEvent::parse("text", "[1]").is_err());
        let turn = r#"{"text":"so far","state":"working","context":{"used":5,"size":10}}"#;
        let Some(StreamEvent::State { turn }) = StreamEvent::parse("state", turn).unwrap() else {
            panic!("not a state");
        };
        assert_eq!(turn.context, Some(ContextUse { used: 5, size: 10 }));
        let turn = r#"{"text":"","state":"working","context":{"used":5}}"#;
        let Some(StreamEvent::State { turn }) = StreamEvent::parse("state", turn).unwrap() else {
            panic!("not a state");
        };
        assert_eq!(turn.context, None, "how full it is can't be told");
        let turn = r#"{"text":"","state":"done","capabilities":{"images":true,"steer":false},"policy":"judge"}"#;
        let Some(StreamEvent::State { turn }) = StreamEvent::parse("state", turn).unwrap() else {
            panic!("not a state");
        };
        let caps = turn.capabilities.unwrap();
        assert_eq!(
            (caps.images, caps.steer, caps.audio),
            (Some(true), Some(false), None)
        );
        assert_eq!(turn.policy, Some(Policy::Judge));
    }

    #[test]
    fn an_item_keeps_its_kind_text_and_encoding() {
        let data = r#"{"id":3,"at":9,"kind":"agent","text":"hello","stop_reason":"end_turn","reactions":[{"by":"owner","emoji":"🐦"}]}"#;
        let Some(StreamEvent::Item { item }) = StreamEvent::parse("item", data).unwrap() else {
            panic!("not an item");
        };
        assert_eq!((item.id, item.kind.as_str()), (3, "agent"));
        assert_eq!(item.text.as_deref(), Some("hello"));
        assert_eq!(item.reactions[0].emoji, "🐦");
        assert!(item.reactions[0].own);
        assert!(item.encoded.contains(r#""stop_reason":"end_turn""#));
    }

    #[test]
    fn a_queue_and_a_room_turn_come_across() {
        let q = r#"[{"text":"next","random_id":"r1","via":"voice","routine":{"id":"a","name":"Daily"}}]"#;
        let Some(StreamEvent::Queue { queued }) = StreamEvent::parse("queue", q).unwrap() else {
            panic!("not a queue");
        };
        assert!(queued[0].voice);
        assert_eq!(queued[0].routine.as_deref(), Some("Daily"));
        let t = StreamEvent::parse("room-turn", r#"{"member":"ada","reason":"mention"}"#).unwrap();
        let want = RoomTurn {
            doing: String::new(),
            member: "ada".into(),
            reason: cooee_proto::Reason::Mention,
        };
        assert_eq!(t, Some(StreamEvent::RoomTurn { turn: want }));
        assert_eq!(
            StreamEvent::parse("reset", "{}").unwrap(),
            Some(StreamEvent::Reset)
        );
    }
    #[test]
    fn a_newer_ask_in_a_group_comes_as_an_update_line_that_waits() {
        for waits in [true, false] {
            let ask = format!(
                r#"{{"member":"ada","session":"s","item":{{"id":1,"at":1,"kind":"retina","waits":{waits}}}}}"#
            );
            let page = format!(
                r#"{{"items":[],"skipped_before":0,"skipped_after":0,"turn":{{"text":"","state":"blocked"}},"cursor":"","queue":[],"asks":[{ask}]}}"#
            );
            let slice = api::codec::decode(page.as_bytes()).unwrap();
            let loaded = super::super::ThreadPage::new(slice).unwrap().asks.remove(0);
            let Some(StreamEvent::RoomAsk { ask }) = StreamEvent::parse("room-ask", &ask).unwrap()
            else {
                panic!("not an ask");
            };
            assert_eq!(ask, loaded);
            let text = "Update Cooee to see this".into();
            assert_eq!(ask.item.body, crate::models::ItemBody::Note { text });
            assert_eq!(ask.waits, waits);
        }
    }
}
