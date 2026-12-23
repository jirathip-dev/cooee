//! `UniFFI` exports for `GET /api/v1/speech` catalog types, pick reconciliation, and voice note helpers.

use super::VoiceEngine;

/// One `WhisperKit` STT model offered by the server.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SpeechVariant {
    pub name: String,
    pub repo: String,
    pub label: String,
    pub megabytes: u64,
    pub note: Option<String>,
}

impl From<cooee_voice::SpeechVariant> for SpeechVariant {
    fn from(v: cooee_voice::SpeechVariant) -> Self {
        let repo = v.effective_repo().to_owned();
        Self {
            name: v.name,
            repo,
            label: v.label,
            megabytes: v.megabytes,
            note: v.note,
        }
    }
}

impl From<SpeechVariant> for cooee_voice::SpeechVariant {
    fn from(v: SpeechVariant) -> Self {
        let repo = (v.repo != cooee_voice::DEFAULT_SPEECH_REPO).then_some(v.repo);
        Self {
            name: v.name,
            repo,
            label: v.label,
            megabytes: v.megabytes,
            note: v.note,
        }
    }
}

/// One TTS voice (Kokoro or Apple system) offered by the server.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TtsVoice {
    pub id: String,
    pub engine: VoiceEngine,
    pub label: String,
    pub language: String,
    pub megabytes: u64,
    pub note: Option<String>,
}

impl From<cooee_voice::TtsVoice> for TtsVoice {
    fn from(v: cooee_voice::TtsVoice) -> Self {
        Self {
            id: v.id,
            engine: v.engine.into(),
            label: v.label,
            language: v.language,
            megabytes: v.megabytes,
            note: v.note,
        }
    }
}

impl From<TtsVoice> for cooee_voice::TtsVoice {
    fn from(v: TtsVoice) -> Self {
        Self {
            id: v.id,
            engine: v.engine.into(),
            label: v.label,
            language: v.language,
            megabytes: v.megabytes,
            note: v.note,
        }
    }
}

/// Server speech catalog from `GET /api/v1/speech`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SpeechCatalog {
    pub default_model: String,
    pub pause_ms: Option<u32>,
    pub models: Vec<SpeechVariant>,
    pub voices: Vec<TtsVoice>,
    pub default_voice: Option<String>,
    pub broken: Option<String>,
}

impl From<cooee_voice::SpeechCatalog> for SpeechCatalog {
    fn from(c: cooee_voice::SpeechCatalog) -> Self {
        Self {
            default_model: c.default,
            pause_ms: c.pause.and_then(|p| u32::try_from(p).ok()),
            models: c.models.into_iter().map(Into::into).collect(),
            voices: c.voices.into_iter().map(Into::into).collect(),
            default_voice: c.default_voice,
            broken: c.broken,
        }
    }
}

impl From<SpeechCatalog> for cooee_voice::SpeechCatalog {
    fn from(c: SpeechCatalog) -> Self {
        Self {
            default: c.default_model,
            pause: c.pause_ms.map(u64::from),
            models: c.models.into_iter().map(Into::into).collect(),
            voices: c.voices.into_iter().map(Into::into).collect(),
            default_voice: c.default_voice,
            broken: c.broken,
        }
    }
}

/// Device's picked STT model and its cached variant info.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SpeechPick {
    pub name: Option<String>,
    pub kept: Option<SpeechVariant>,
}

/// Result of reconciling a [`SpeechPick`] with a freshly fetched [`SpeechCatalog`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ReconciledPick {
    pub pick: SpeechPick,
    pub notice: Option<String>,
}

/// Reconciles `pick` against `catalog`, returning the updated pick and optional notice.
#[uniffi::export]
#[must_use]
pub fn reconcile_speech_pick(pick: SpeechPick, catalog: SpeechCatalog) -> ReconciledPick {
    let mut core_pick = cooee_voice::SpeechPick {
        name: pick.name,
        kept: pick.kept.map(Into::into),
    };
    let core_catalog: cooee_voice::SpeechCatalog = catalog.into();
    let notice = core_pick.reconcile(&core_catalog);
    ReconciledPick {
        pick: SpeechPick {
            name: core_pick.name,
            kept: core_pick.kept.map(Into::into),
        },
        notice,
    }
}

/// Parsed voice note attachment metadata.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct VoiceNoteMeta {
    pub filename: String,
    pub seconds: u32,
}

/// Gesture outcome while holding the composer's mic button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SlideAction {
    None,
    Cancel,
    Lock,
}

#[uniffi::export]
#[allow(clippy::needless_pass_by_value, reason = "UniFFI passes owned String")]
#[must_use]
pub fn parse_voice_note(filename: String) -> Option<VoiceNoteMeta> {
    cooee_voice::parse_voice_note(&filename).map(|m| VoiceNoteMeta {
        filename: m.filename,
        seconds: m.seconds,
    })
}

#[uniffi::export]
#[must_use]
pub fn voice_note_filename(seconds: u32) -> String {
    cooee_voice::voice_note_filename(seconds)
}

#[uniffi::export]
#[must_use]
pub fn voice_note_clock(tenths: u32) -> String {
    cooee_voice::voice_note_clock(tenths)
}

#[uniffi::export]
#[must_use]
pub fn voice_mm_ss(seconds: u32) -> String {
    cooee_voice::voice_mm_ss(seconds)
}

#[uniffi::export]
#[must_use]
pub fn voice_note_slide(dx: f32, dy: f32) -> SlideAction {
    match cooee_voice::voice_note_slide(dx, dy) {
        cooee_voice::SlideAction::None => SlideAction::None,
        cooee_voice::SlideAction::Cancel => SlideAction::Cancel,
        cooee_voice::SlideAction::Lock => SlideAction::Lock,
    }
}
