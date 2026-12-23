//! `UniFFI` exports for spoken-line cleaning and incremental streaming TTS sentence chunking.

use std::sync::{Arc, Mutex, PoisonError};

use cooee_voice::{self, SentenceStream};

/// Which TTS engine renders a spoken line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum VoiceEngine {
    System,
    Kokoro,
}

impl From<cooee_voice::VoiceEngine> for VoiceEngine {
    fn from(e: cooee_voice::VoiceEngine) -> Self {
        match e {
            cooee_voice::VoiceEngine::System => Self::System,
            cooee_voice::VoiceEngine::Kokoro => Self::Kokoro,
        }
    }
}

impl From<VoiceEngine> for cooee_voice::VoiceEngine {
    fn from(e: VoiceEngine) -> Self {
        match e {
            VoiceEngine::System => Self::System,
            VoiceEngine::Kokoro => Self::Kokoro,
        }
    }
}

/// Clean sentence ready to be synthesized by a streaming TTS engine.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SpokenLine {
    pub text: String,
    pub language: String,
    pub engine: VoiceEngine,
    pub voice: Option<String>,
}

impl From<cooee_voice::SpokenLine> for SpokenLine {
    fn from(l: cooee_voice::SpokenLine) -> Self {
        Self {
            text: l.text,
            language: l.language,
            engine: l.engine.into(),
            voice: l.voice,
        }
    }
}

/// Cleans markdown into a speakable line (or `None` if code/URLs only).
#[uniffi::export]
#[allow(clippy::needless_pass_by_value, reason = "UniFFI passes owned values")]
#[must_use]
pub fn spoken_line(
    markdown: String,
    languages: Vec<String>,
    engine: VoiceEngine,
    voice: Option<String>,
) -> Option<SpokenLine> {
    cooee_voice::spoken_line(&markdown, &languages, engine.into(), voice).map(Into::into)
}

/// Incremental sentence chunker for low-latency streaming TTS during a call.
#[derive(uniffi::Object)]
pub struct SentenceChunker(Mutex<SentenceStream>);

#[uniffi::export]
impl SentenceChunker {
    #[uniffi::constructor]
    #[must_use]
    pub fn new(languages: Vec<String>, engine: VoiceEngine, voice: Option<String>) -> Arc<Self> {
        Arc::new(Self(Mutex::new(SentenceStream::new(
            languages,
            engine.into(),
            voice,
        ))))
    }

    #[allow(clippy::needless_pass_by_value, reason = "UniFFI passes owned String")]
    pub fn push(&self, delta: String) -> Vec<SpokenLine> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(&delta)
            .into_iter()
            .map(Into::into)
            .collect()
    }

    pub fn flush(&self) -> Option<SpokenLine> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .flush()
            .map(Into::into)
    }

    pub fn reset(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .reset();
    }
}
