//! Spoken reply preparation and incremental streaming TTS sentence chunking
//! (port of legacy `Spoken.swift` plus Slice 2 streaming sentence feed for Kokoro / System voices).

use serde::{Deserialize, Serialize};

use super::plain;

/// Which TTS engine renders a spoken line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceEngine {
    #[default]
    System,
    Kokoro,
}

/// One clean sentence ready to be spoken aloud.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpokenLine {
    pub text: String,
    pub language: String,
    pub engine: VoiceEngine,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
}

/// Strips fenced code blocks, list/heading/quote prefixes, inline markdown, and URLs, returning a [`SpokenLine`]
/// (or `None` when nothing speakable remains).
#[must_use]
pub fn spoken_line(
    markdown: &str,
    languages: &[String],
    engine: VoiceEngine,
    voice: Option<String>,
) -> Option<SpokenLine> {
    let mut fenced = false;
    let mut kept = Vec::new();
    for raw in markdown.split('\n') {
        let line = raw.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            fenced = !fenced;
        } else if !fenced {
            kept.push(strip_block_prefix(line));
        }
    }
    let clean = strip_urls(&plain(&kept.join("\n")));
    let collapsed: String = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if !collapsed.chars().any(char::is_alphanumeric) {
        return None;
    }
    let language = detect_language(&collapsed, languages);
    Some(SpokenLine {
        text: collapsed,
        language,
        engine,
        voice,
    })
}

fn strip_block_prefix(line: &str) -> &str {
    let trimmed = line.trim_start();
    // Headings: up to 6 `#` followed by whitespace.
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes)
        && let Some(rest) = trimmed.get(hashes..)
        && let Some(stripped) = rest.strip_prefix(char::is_whitespace)
    {
        return stripped.trim_start();
    }
    // Bullets or blockquote: `- `, `* `, `+ `, `> `.
    if let Some(first) = trimmed.chars().next()
        && matches!(first, '-' | '*' | '+' | '>')
        && let Some(rest) = trimmed.get(1..)
        && let Some(stripped) = rest.strip_prefix(char::is_whitespace)
    {
        return stripped.trim_start();
    }
    // Ordered list: `1. ` or `1) `.
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0
        && let Some(rest) = trimmed.get(digits..)
        && (rest.starts_with(". ") || rest.starts_with(") "))
    {
        return rest.get(2..).unwrap_or_default().trim_start();
    }
    trimmed
}

fn strip_urls(text: &str) -> String {
    text.split_whitespace()
        .filter(|word| !word.starts_with("http://") && !word.starts_with("https://"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn has_thai(text: &str) -> bool {
    text.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c))
}

fn detect_language(text: &str, preferred: &[String]) -> String {
    if has_thai(text) {
        return "th".to_owned();
    }
    preferred
        .iter()
        .find(|l| !l.eq_ignore_ascii_case("th") && !l.starts_with("th-"))
        .cloned()
        .unwrap_or_else(|| "en".to_owned())
}

/// Incremental sentence chunker for streaming TTS: feeds LLM text deltas and yields complete [`SpokenLine`]s
/// as soon as sentence boundaries arrive, skipping fenced code blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentenceStream {
    languages: Vec<String>,
    engine: VoiceEngine,
    voice: Option<String>,
    buffer: String,
    fenced: bool,
    line_start: bool,
}

impl SentenceStream {
    const SOFT_CLAUSE_CHARS: usize = 120;
    const SOFT_THAI_CHARS: usize = 80;
    const SOFT_SPACE_CHARS: usize = 160;

    /// Creates a new stream targeting `engine` / `voice` with preferred `languages`.
    #[must_use]
    pub const fn new(languages: Vec<String>, engine: VoiceEngine, voice: Option<String>) -> Self {
        Self {
            languages,
            engine,
            voice,
            buffer: String::new(),
            fenced: false,
            line_start: true,
        }
    }

    /// Cleans a complete markdown reply using this stream's configured languages and voice.
    #[must_use]
    pub(crate) fn speak_full(&self, markdown: &str) -> Option<SpokenLine> {
        self.make_line(markdown)
    }

    /// Clears buffered text and fence state (e.g., on barge-in / hush).
    pub fn reset(&mut self) {
        self.buffer.clear();
        self.fenced = false;
        self.line_start = true;
    }

    /// Appends a streaming markdown `delta` and returns any complete sentences ready for immediate synthesis.
    pub fn push(&mut self, delta: &str) -> Vec<SpokenLine> {
        let mut emitted = Vec::new();
        for ch in delta.chars() {
            if ch == '\n' {
                self.handle_newline(&mut emitted);
                continue;
            }
            self.buffer.push(ch);
            if self.line_start && !ch.is_whitespace() {
                self.line_start = false;
            }
            if !self.fenced
                && let Some(cut) = self.boundary_index()
            {
                let head: String = self.buffer.drain(..cut).collect();
                if let Some(line) = self.make_line(&head) {
                    emitted.push(line);
                }
            }
        }
        emitted
    }

    /// Flushes any trailing buffered text when the turn completes.
    pub fn flush(&mut self) -> Option<SpokenLine> {
        let tail = std::mem::take(&mut self.buffer);
        self.line_start = true;
        if self.fenced {
            self.fenced = false;
            return None;
        }
        let trimmed = tail.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            return None;
        }
        self.make_line(&tail)
    }

    fn handle_newline(&mut self, emitted: &mut Vec<SpokenLine>) {
        let trimmed = self.buffer.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            self.fenced = !self.fenced;
            self.buffer.clear();
            self.line_start = true;
            return;
        }
        if self.fenced {
            self.buffer.clear();
            self.line_start = true;
            return;
        }
        let line = std::mem::take(&mut self.buffer);
        self.line_start = true;
        if let Some(spoken) = self.make_line(&line) {
            emitted.push(spoken);
        }
    }

    fn boundary_index(&self) -> Option<usize> {
        let trimmed = self.buffer.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            return None;
        }
        let mut chars = self.buffer.chars();
        let last = chars.next_back()?;
        // Immediate CJK/fullwidth sentence stops.
        if matches!(last, '。' | '！' | '？') {
            return Some(self.buffer.len());
        }
        if !last.is_whitespace() {
            return None;
        }
        let prev = chars.next_back()?;
        // ASCII sentence stop followed by whitespace: `. `, `! `, `? ` (avoiding `1. ` list markers).
        if matches!(prev, '!' | '?') || (prev == '.' && !is_list_number(trimmed)) {
            return Some(self.buffer.len());
        }
        let count = trimmed.chars().count();
        if matches!(prev, ',' | ';' | ':') && count >= Self::SOFT_CLAUSE_CHARS {
            return Some(self.buffer.len());
        }
        // Space-delimited clause split for Thai (no sentence-ending punctuation) and long unpunctuated runs.
        if !prev.is_whitespace()
            && ((has_thai(trimmed) && count >= Self::SOFT_THAI_CHARS)
                || count >= Self::SOFT_SPACE_CHARS)
        {
            return Some(self.buffer.len());
        }
        None
    }

    fn make_line(&self, text: &str) -> Option<SpokenLine> {
        spoken_line(text, &self.languages, self.engine, self.voice.clone())
    }
}

fn is_list_number(trimmed: &str) -> bool {
    let without_space = trimmed.trim_end();
    without_space
        .strip_suffix('.')
        .is_some_and(|head| !head.is_empty() && head.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spoken_line_drops_code_fences_urls_and_markdown_and_detects_thai() {
        let md = "# Summary\n- Revenue is **up 12%**.\n```sql\nselect * from x\n```\nSee https://sec.gov/10q now.";
        let line = spoken_line(
            md,
            &["en".into()],
            VoiceEngine::Kokoro,
            Some("af_heart".into()),
        )
        .unwrap();
        assert_eq!(line.text, "Summary Revenue is up 12%. See now.");
        assert_eq!(line.language, "en");
        assert_eq!(line.engine, VoiceEngine::Kokoro);

        let thai = spoken_line("สวัสดี **ครับ**", &["en".into()], VoiceEngine::System, None).unwrap();
        assert_eq!(
            (thai.text.as_str(), thai.language.as_str()),
            ("สวัสดี ครับ", "th")
        );

        assert_eq!(
            spoken_line("```rust\nfn main() {}\n```", &[], VoiceEngine::System, None),
            None
        );
    }

    #[test]
    fn sentence_stream_emits_sentences_incrementally_and_skips_code() {
        let mut s = SentenceStream::new(vec!["en".into()], VoiceEngine::Kokoro, None);
        assert_eq!(s.push("Revenue rose "), Vec::new());
        let first = s.push("by 12%. Next ");
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].text, "Revenue rose by 12%.");
        let second = s.push("quarter looks strong!\n```py\nprint(1)\n```\nDone");
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].text, "Next quarter looks strong!");
        let last = s.flush().unwrap();
        assert_eq!(last.text, "Done");
    }

    #[test]
    fn sentence_stream_splits_thai_clauses_on_spaces_before_end_of_reply() {
        let mut s = SentenceStream::new(vec!["en".into()], VoiceEngine::System, None);
        // Short Thai phrase stays buffered until enough clause text has accumulated.
        assert_eq!(s.push("สวัสดีครับ "), Vec::new());
        let emitted = s.push(
            "สรุปรายงานไตรมาสสองรายได้รวมเพิ่มขึ้นสิบสองเปอร์เซ็นต์เมื่อเทียบกับปีก่อน และอัตรากำไรขั้นต้นดีขึ้นมาก ",
        );
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].language, "th");
        assert_eq!(
            emitted[0].text,
            "สวัสดีครับ สรุปรายงานไตรมาสสองรายได้รวมเพิ่มขึ้นสิบสองเปอร์เซ็นต์เมื่อเทียบกับปีก่อน"
        );
        let tail = s.push("คาดว่าจะเติบโตต่อเนื่อง");
        assert_eq!(tail, Vec::new());
        let flushed = s.flush().unwrap();
        assert_eq!(flushed.language, "th");
        assert_eq!(flushed.text, "และอัตรากำไรขั้นต้นดีขึ้นมาก คาดว่าจะเติบโตต่อเนื่อง");
    }
}
