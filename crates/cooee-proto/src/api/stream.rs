use serde::{Deserialize, Serialize};

use super::{Alert, AlertOver, CodecError, RoomAsk, RoomStop, codec};
use crate::{Item, Queued, RoomTurn, Turn};

/// An event's empty payload: its data is `{}`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Empty {}

/// A `text` event's payload: streamed reply text since the last one (at most one event each 40 ms).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextChunk {
    /// The new text.
    pub text: String,
}

/// One event a stream sends: its SSE event name ([`StreamEvent::name`]) is the variant's kebab-case tag, its data line is the payload ([`StreamEvent::data`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "kebab-case")]
pub enum StreamEvent {
    Item(Item),
    Text(TextChunk),
    State(Turn),
    Queue(Vec<Queued>),
    RoomAsk(RoomAsk),
    RoomTurn(RoomTurn),
    RoomStop(RoomStop),
    Reset(Empty),
    Changed(Empty),
    Alert(Alert),
    AlertOver(AlertOver),
}

impl StreamEvent {
    /// The SSE event name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Item(_) => "item",
            Self::Text(_) => "text",
            Self::State(_) => "state",
            Self::Queue(_) => "queue",
            Self::RoomAsk(_) => "room-ask",
            Self::RoomTurn(_) => "room-turn",
            Self::RoomStop(_) => "room-stop",
            Self::Reset(_) => "reset",
            Self::Changed(_) => "changed",
            Self::Alert(_) => "alert",
            Self::AlertOver(_) => "alert-over",
        }
    }

    /// The SSE data line: the payload alone, through the [`codec`].
    pub fn data(&self) -> Result<String, CodecError> {
        match self {
            Self::Item(i) => codec::encode_text(i),
            Self::Text(t) => codec::encode_text(t),
            Self::State(t) => codec::encode_text(t),
            Self::Queue(q) => codec::encode_text(q),
            Self::RoomAsk(a) => codec::encode_text(a),
            Self::RoomTurn(t) => codec::encode_text(t),
            Self::RoomStop(s) => codec::encode_text(s),
            Self::Reset(e) | Self::Changed(e) => codec::encode_text(e),
            Self::Alert(a) => codec::encode_text(a),
            Self::AlertOver(o) => codec::encode_text(o),
        }
    }

    /// The event named `name` with data line `data`: what a client reads off the stream.
    pub fn parse(name: &str, data: &str) -> Result<Self, CodecError> {
        let d = data.as_bytes();
        Ok(match name {
            "item" => Self::Item(codec::decode(d)?),
            "text" => Self::Text(codec::decode(d)?),
            "state" => Self::State(codec::decode(d)?),
            "queue" => Self::Queue(codec::decode(d)?),
            "room-ask" => Self::RoomAsk(codec::decode(d)?),
            "room-turn" => Self::RoomTurn(codec::decode(d)?),
            "room-stop" => Self::RoomStop(codec::decode(d)?),
            "reset" => Self::Reset(codec::decode(d)?),
            "changed" => Self::Changed(codec::decode(d)?),
            "alert" => Self::Alert(codec::decode(d)?),
            "alert-over" => Self::AlertOver(codec::decode(d)?),
            other => return Err(CodecError::new(format!("no event {other}"))),
        })
    }

    /// Whether it is a `text` event.
    #[must_use]
    pub const fn is_text(&self) -> bool {
        matches!(self, Self::Text(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Reason;

    #[test]
    fn each_event_names_itself_and_its_data_round_trips() {
        let events = [
            StreamEvent::Text(TextChunk { text: "hi".into() }),
            StreamEvent::State(Turn::default()),
            StreamEvent::Queue(Vec::new()),
            StreamEvent::RoomTurn(RoomTurn {
                doing: "Reading notes.md".into(),
                member: "ada".into(),
                reason: Reason::Round,
            }),
            StreamEvent::RoomStop(RoomStop {
                reason: "done".into(),
            }),
            StreamEvent::Reset(Empty {}),
            StreamEvent::Changed(Empty {}),
            StreamEvent::Alert(Alert {
                tag: "t1".into(),
                title: "Chief needs you".into(),
                ..Alert::default()
            }),
            StreamEvent::AlertOver(AlertOver { tag: "t1".into() }),
        ];
        for e in events {
            let data = e.data().unwrap();
            assert_eq!(StreamEvent::parse(e.name(), &data).unwrap(), e);
        }
        let stop = StreamEvent::RoomStop(RoomStop {
            reason: "cap".into(),
        });
        assert_eq!(stop.data().unwrap(), r#"{"reason":"cap"}"#);
        assert_eq!(StreamEvent::Reset(Empty {}).data().unwrap(), "{}");
        let tagged = codec::encode_text(&stop).unwrap();
        assert_eq!(tagged, r#"{"event":"room-stop","data":{"reason":"cap"}}"#);
    }

    #[test]
    fn an_item_event_carries_its_card_and_decodes_back() {
        let ask = br#"{"id":2,"at":5,"seq":1,"kind":"approval","tool":"Edit a.rs","options":[{"id":"allow","name":"Allow","kind":"allow_once"}]}"#;
        let item: Item = codec::decode(ask).unwrap();
        let event = StreamEvent::Item(item);
        let data = event.data().unwrap();
        assert!(data.contains(r#""waits":true"#), "{data}");
        assert!(data.contains(r#""card":{"kind":"approval""#), "{data}");
        assert_eq!(StreamEvent::parse("item", &data).unwrap(), event);
        assert!(StreamEvent::parse("hello", "{}").is_err());
    }
}
