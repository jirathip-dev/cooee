//! Server-sent events off a byte stream (port of the legacy `SSELines` + `SSEParser`): bytes split into lines on
//! `\r\n`, `\n` or a bare `\r` (all three end a line in the SSE spec, a `\r\n` split across chunks still one),
//! lines into frames on a blank line, `id` kept across frames (an empty `id:` doesn't clear it). A line or frame
//! longer than the parser's limit is dropped whole, so a peer that never sends a newline can't grow the buffer
//! without bound.

use std::sync::Mutex;

use crate::StreamEvent;

/// One dispatched event: the last `id` seen, its name (`message` when none was given) and its joined data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub id: String,
    pub event: String,
    pub data: String,
}

/// The most bytes one frame (or one line of it) may hold before it's dropped: far above any real event (an item
/// with its cards), far below what would hurt an extension's memory budget.
pub const MAX_FRAME: usize = 4 << 20;

impl Frame {
    /// Its typed event: `None` for an unknown name or data that doesn't decode (the stream goes on without it).
    #[must_use]
    pub fn event(&self) -> Option<StreamEvent> {
        StreamEvent::parse(&self.event, &self.data).ok().flatten()
    }
}

/// Bytes in, frames out.
#[derive(Debug)]
pub struct Parser {
    buffer: Vec<u8>,
    id: String,
    event: String,
    data: Vec<String>,
    /// Bytes held for the frame being read.
    size: usize,
    limit: usize,
    /// Dropping the rest of an overlong line.
    skipping: bool,
    /// The frame being read lost a line: dropped at its blank line.
    broken: bool,
    /// The last line ended on a `\r` at the chunk's end: a `\n` opening the next chunk belongs to it.
    after_cr: bool,
}

impl Parser {
    /// A parser whose `id` starts at `id` (the cursor the stream resumed from), dropping frames over [`MAX_FRAME`].
    #[must_use]
    pub fn new(id: &str) -> Self {
        Self::with_limit(id, MAX_FRAME)
    }

    /// A parser dropping any line or frame over `limit` bytes.
    #[must_use]
    pub fn with_limit(id: &str, limit: usize) -> Self {
        Self {
            buffer: Vec::new(),
            id: id.to_owned(),
            event: String::new(),
            data: Vec::new(),
            size: 0,
            limit,
            skipping: false,
            broken: false,
            after_cr: false,
        }
    }

    /// The last `id` seen.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Feeds `chunk`, returning every frame it completed.
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<Frame> {
        if chunk.is_empty() {
            return Vec::new();
        }
        // What's left from the last chunk holds no line ending, so the search starts at this chunk: a long line
        // arriving in small chunks isn't rescanned each time.
        let mut scanned = self.buffer.len();
        self.buffer.extend_from_slice(chunk);
        let mut frames = Vec::new();
        let mut start = usize::from(
            std::mem::take(&mut self.after_cr) && self.buffer.first().copied() == Some(b'\n'),
        );
        while let Some(at) = self
            .buffer
            .get(start.max(scanned)..)
            .and_then(|tail| tail.iter().position(|&b| b == b'\n' || b == b'\r'))
        {
            let end = start.max(scanned) + at;
            scanned = 0;
            let line = self
                .buffer
                .get(start..end)
                .map_or_default(|b| String::from_utf8_lossy(b).into_owned());
            start = end + 1;
            if self.buffer.get(end).copied() == Some(b'\r') {
                match self.buffer.get(start) {
                    Some(b'\n') => start += 1,
                    Some(_) => {}
                    None => self.after_cr = true,
                }
            }
            // The tail of a line already dropped for its length.
            if !std::mem::take(&mut self.skipping) {
                frames.extend(self.line(&line));
            }
        }
        self.buffer.drain(..start);
        if self.buffer.len() > self.limit {
            self.buffer.clear();
            self.skipping = true;
            self.broken = true;
        }
        frames
    }

    fn line(&mut self, line: &str) -> Option<Frame> {
        if line.is_empty() {
            let (event, data) = (
                std::mem::take(&mut self.event),
                std::mem::take(&mut self.data),
            );
            self.size = 0;
            if std::mem::take(&mut self.broken) || (data.is_empty() && event.is_empty()) {
                return None;
            }
            let event = if event.is_empty() {
                "message".to_owned()
            } else {
                event
            };
            return Some(Frame {
                id: self.id.clone(),
                event,
                data: data.join("\n"),
            });
        }
        if line.starts_with(':') {
            return None;
        }
        let (key, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value).to_owned();
        self.size += value.len();
        if self.size > self.limit {
            self.broken = true;
            self.data.clear();
            return None;
        }
        match key {
            // An empty `id:` keeps the cursor: resuming from "now" would drop events.
            "id" if !value.is_empty() => self.id = value,
            "event" => self.event = value,
            "data" => self.data.push(value),
            _ => {}
        }
        None
    }
}

/// A Swift-held SSE decoder: bytes in, typed events out, for a stream the app reads itself (an extension's
/// background session).
#[derive(uniffi::Object)]
pub struct SseDecoder {
    parser: Mutex<Parser>,
}

#[uniffi::export]
impl SseDecoder {
    /// A decoder resuming after `last_id`.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "UniFFI hands an exported function owned values"
    )]
    #[uniffi::constructor]
    #[must_use]
    pub fn new(last_id: String) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            parser: Mutex::new(Parser::new(&last_id)),
        })
    }

    /// Feeds `chunk`, returning every event it completed, in order. A frame with an unknown name, or whose data
    /// doesn't decode, is skipped: one bad frame never costs the good ones around it.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "UniFFI hands an exported function owned values"
    )]
    pub fn feed(&self, chunk: Vec<u8>) -> Vec<StreamEvent> {
        let frames = self.lock().feed(&chunk);
        frames.iter().filter_map(Frame::event).collect()
    }

    /// The last event id seen: the cursor to resume from.
    pub fn last_id(&self) -> String {
        self.lock().id().to_owned()
    }
}

impl SseDecoder {
    fn lock(&self) -> std::sync::MutexGuard<'_, Parser> {
        self.parser
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_split_across_chunks_keep_their_id_and_join_data() {
        let mut p = Parser::new("4");
        assert_eq!(p.feed(b"event: text\r\ndata: {\"te"), []);
        let frames = p.feed(b"xt\":\"a\"}\r\n\r\n: ping\n\nid: 7\ndata: one\ndata: two\n\n");
        assert_eq!(
            frames,
            [
                Frame {
                    id: "4".into(),
                    event: "text".into(),
                    data: r#"{"text":"a"}"#.into()
                },
                Frame {
                    id: "7".into(),
                    event: "message".into(),
                    data: "one\ntwo".into()
                }
            ]
        );
        assert_eq!(p.id(), "7");
    }

    #[test]
    fn a_bare_cr_ends_a_line_and_a_crlf_split_across_chunks_ends_only_one() {
        let mut p = Parser::new("");
        let frames = p.feed(b"id: 1\revent: changed\rdata: {}\r\r");
        assert_eq!(frames.len(), 1);
        assert_eq!((frames[0].event.as_str(), p.id()), ("changed", "1"));
        assert_eq!(p.feed(b"data: a\r"), []);
        let frames = p.feed(b"\ndata: b\r\n\r\n");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data, "a\nb");
    }

    #[test]
    fn a_field_without_a_colon_or_space_still_reads() {
        let mut p = Parser::new("");
        let frames = p.feed(b"event:reset\ndata\n\n");
        assert_eq!(
            (frames[0].event.as_str(), frames[0].data.as_str()),
            ("reset", "")
        );
    }

    #[test]
    fn the_decoder_types_events_and_skips_unknown_names() {
        let d = SseDecoder::new(String::new());
        let events =
            d.feed(b"event: hello\ndata: {}\n\nid: 9\nevent: changed\ndata: {}\n\n".to_vec());
        assert_eq!(events, [StreamEvent::Changed]);
        assert_eq!(d.last_id(), "9");
    }

    #[test]
    fn a_bad_frame_costs_only_itself_not_the_events_around_it() {
        let d = SseDecoder::new(String::new());
        let events = d.feed(
            concat!(
                "id: 1\nevent: text\ndata: {\"text\":\"a\"}\n\n",
                "id: 2\nevent: text\ndata: nope\n\n",
                "id: 3\nevent: changed\ndata: {}\n\n"
            )
            .as_bytes()
            .to_vec(),
        );
        let text = StreamEvent::Text { text: "a".into() };
        assert_eq!(events, [text, StreamEvent::Changed]);
        assert_eq!(d.last_id(), "3");
    }

    #[test]
    fn an_overlong_line_is_dropped_with_its_frame_and_the_buffer_stays_bounded() {
        let mut p = Parser::with_limit("", 16);
        assert_eq!(p.feed(b"event: text\ndata: "), []);
        for _ in 0..100 {
            assert_eq!(p.feed(&[b'x'; 64]), []);
            assert!(p.buffer.len() <= 16);
        }
        let frames = p.feed(b"xx\nid: 8\n\nevent: changed\ndata: {}\n\n");
        assert_eq!(frames.len(), 1);
        assert_eq!((frames[0].event.as_str(), p.id()), ("changed", "8"));
    }

    #[test]
    fn a_frame_of_many_short_lines_over_the_limit_is_dropped() {
        let mut p = Parser::with_limit("", 16);
        let frames = p.feed(b"data: 0123456789\ndata: 0123456789\n\ndata: ok\n\n");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data, "ok");
    }

    #[test]
    fn a_long_line_fed_a_byte_at_a_time_still_ends_where_its_line_ending_is() {
        let mut p = Parser::new("");
        let line = format!("data: {}\r\n\r\nid: 9\n\n", "x".repeat(10_000));
        let frames: Vec<Frame> = line.bytes().flat_map(|b| p.feed(&[b])).collect();
        assert_eq!(frames.len(), 1);
        assert_eq!((frames[0].data.len(), p.id()), (10_000, "9"));
    }
}
