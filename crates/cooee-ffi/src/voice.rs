//! `UniFFI` voice v2 bridge: VAD hysteresis gate, throttled audio meter, barge-in turn machine,
//! spoken-line cleaner, streaming TTS sentence chunker, speech catalog, voice notes, and bird audio/haptics.

pub mod audio;
pub mod catalog;
pub mod dictation;
pub mod spoken;
pub mod store;
pub mod tts;
pub mod turns;

pub use audio::{BirdSound, BirdTouchKind, HapticCue, bird_haptic_cue, synthesize_bird_sound};
pub use catalog::{
    ReconciledPick, SlideAction, SpeechCatalog, SpeechPick, SpeechVariant, TtsVoice, VoiceNoteMeta,
    parse_voice_note, reconcile_speech_pick, voice_mm_ss, voice_note_clock, voice_note_filename,
    voice_note_slide,
};
pub use dictation::{DictationAction, DictationHandle, DictationSnapshot};
pub use spoken::{SentenceChunker, SpokenLine, VoiceEngine, spoken_line};
pub use store::{SpeechDownloadListener, SpeechStoreHandle};
pub use tts::{KokoroClient, PcmChunkListener, kokoro_client_from_env};
pub use turns::{TurnCommand, TurnEngineHandle, TurnEvent, TurnSnapshot};

use std::sync::{Arc, Mutex, PoisonError};

use cooee_voice::{self, Turns, VoiceGate, VoiceMeter};

/// Turn-taking timings for a voice call (ms).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct TurnsConfig {
    pub pause_ms: u32,
    pub onset_ms: u32,
    pub over_ms: u32,
    pub trail_ms: u32,
    pub lead_ms: u32,
}

impl From<Turns> for TurnsConfig {
    fn from(t: Turns) -> Self {
        Self {
            pause_ms: t.pause_ms,
            onset_ms: t.onset_ms,
            over_ms: t.over_ms,
            trail_ms: t.trail_ms,
            lead_ms: t.lead_ms,
        }
    }
}

impl From<TurnsConfig> for Turns {
    fn from(t: TurnsConfig) -> Self {
        Self {
            pause_ms: t.pause_ms,
            onset_ms: t.onset_ms,
            over_ms: t.over_ms,
            trail_ms: t.trail_ms,
            lead_ms: t.lead_ms,
        }
    }
}

/// Default voice v2 turn-taking timings, optionally overriding `pause_ms`.
#[uniffi::export]
#[must_use]
pub fn default_turns(pause_ms: Option<u32>) -> TurnsConfig {
    pause_ms
        .map_or_else(Turns::default, Turns::with_pause_ms)
        .into()
}

/// Remaining silence wait after the VAD silence trail.
#[uniffi::export]
#[must_use]
pub fn turns_wait_ms(turns: TurnsConfig) -> u32 {
    Turns::from(turns).wait_ms()
}

/// Speech or silence edge emitted by [`VoiceGateHandle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum VadEdge {
    Speech,
    Silence,
}

/// Stateful VAD hysteresis gate driven from Swift's audio tap.
#[derive(uniffi::Object)]
pub struct VoiceGateHandle(Mutex<VoiceGate>);

#[uniffi::export]
impl VoiceGateHandle {
    #[uniffi::constructor]
    #[must_use]
    pub fn new(turns: TurnsConfig) -> Arc<Self> {
        Arc::new(Self(Mutex::new(VoiceGate::new(turns.into()))))
    }

    pub fn feed(&self, probability: f32, frame_ms: u32, playing: bool) -> Option<VadEdge> {
        let edge = self.0.lock().unwrap_or_else(PoisonError::into_inner).feed(
            probability,
            frame_ms,
            playing,
        )?;
        Some(match edge {
            cooee_voice::VadEdge::Speech => VadEdge::Speech,
            cooee_voice::VadEdge::Silence => VadEdge::Silence,
        })
    }

    pub fn reset(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .reset();
    }

    pub fn is_open(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_open()
    }
}

/// Stateful 20 Hz throttled voice level meter for the 3D bird and waveform.
#[derive(uniffi::Object)]
pub struct VoiceMeterHandle(Mutex<VoiceMeter>);

#[uniffi::export]
impl VoiceMeterHandle {
    #[uniffi::constructor]
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(VoiceMeter::default())))
    }

    pub fn take(&self, rms: f32, frame_ms: u32) -> Option<f32> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(rms, frame_ms)
    }

    pub fn reset(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .reset();
    }
}
