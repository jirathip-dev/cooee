//! `UniFFI` bridge for `cooee-core`'s composer dictation reducer (`Voice`, `Heard`, `Level`).

use std::sync::{Arc, Mutex, PoisonError};

use cooee_core::voice::{Effect, Event, Heard, Level, Voice};

/// Snapshot of active composer dictation.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DictationSnapshot {
    pub active: bool,
    pub text: String,
    pub level: f32,
}

/// Effect emitted by [`DictationHandle`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DictationAction {
    Start,
    Stop,
    Send { text: String },
}

struct State {
    voice: Voice,
    level: Level,
}

/// Composer dictation reducer backed by `cooee_core::voice::Voice` (`Mic`, `Heard`, `Level`).
#[derive(uniffi::Object)]
pub struct DictationHandle(Mutex<State>);

#[uniffi::export]
impl DictationHandle {
    #[uniffi::constructor]
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(State {
            voice: Voice::default(),
            level: Level::default(),
        })))
    }

    /// Toggles dictation: starts if idle, or stops and emits `Send` if words were heard.
    pub fn toggle(&self) -> Vec<DictationAction> {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        guard.level = Level::default();
        let effects = guard.voice.reduce(Event::Mic);
        map_effects(effects)
    }

    /// Stops dictation without sending the transcript.
    pub fn cancel(&self) -> Vec<DictationAction> {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        guard.level = Level::default();
        if guard.voice.dictation.take().is_some() {
            vec![DictationAction::Stop]
        } else {
            Vec::new()
        }
    }

    /// Records partial + settled speech recognition results.
    #[allow(clippy::needless_pass_by_value, reason = "UniFFI passes owned String")]
    pub fn hear(&self, settled: String, pending: String) -> DictationSnapshot {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = guard.voice.reduce(Event::Heard(Heard { settled, pending }));
        snapshot_of(&guard.voice)
    }

    /// Feeds raw buffer RMS into `cooee_core::voice::Level` and updates dictation level.
    pub fn feed_rms(&self, rms: f32) -> f32 {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let lvl = guard.level.heard(rms);
        let _ = guard.voice.reduce(Event::Level(lvl));
        lvl
    }

    /// Current dictation snapshot.
    pub fn snapshot(&self) -> DictationSnapshot {
        let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        snapshot_of(&guard.voice)
    }
}

fn snapshot_of(voice: &Voice) -> DictationSnapshot {
    match &voice.dictation {
        Some(d) => DictationSnapshot {
            active: true,
            text: d.heard.text(),
            level: d.level,
        },
        None => DictationSnapshot {
            active: false,
            text: String::new(),
            level: 0.0,
        },
    }
}

fn map_effects(effects: Vec<Effect>) -> Vec<DictationAction> {
    let mut out = Vec::new();
    for effect in effects {
        match effect {
            Effect::Dictate => out.push(DictationAction::Start),
            Effect::StopDictating => out.push(DictationAction::Stop),
            Effect::Send(text) => out.push(DictationAction::Send { text }),
            _ => {}
        }
    }
    out
}
