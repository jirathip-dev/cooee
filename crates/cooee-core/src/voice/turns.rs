//! Voice v2 turn-taking, VAD hysteresis gate, throttled voice meter, and clock-driven barge-in reducer
//! (port of legacy `Turns.swift` and `VoiceTurn.swift`).

use serde::{Deserialize, Serialize};

/// How a call takes turns: what counts as speech, echo-resistant barge-in, and the pause that ends a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turns {
    /// Silence before ending the owner's turn, in ms (default 900).
    pub pause_ms: u32,
    /// Continuous speech required to open the gate when idle, in ms (default 160).
    pub onset_ms: u32,
    /// Continuous high-confidence speech required to barge in while playing, in ms (default 240).
    pub over_ms: u32,
    /// Continuous low-probability frames required to close the gate, in ms (default 120).
    pub trail_ms: u32,
    /// Pre-roll audio kept ahead of onset so the first syllable is never clipped, in ms (default 320).
    pub lead_ms: u32,
}

impl Default for Turns {
    fn default() -> Self {
        Self::with_pause_ms(900)
    }
}

impl Turns {
    /// Default turn timings with a custom silence pause.
    #[must_use]
    pub const fn with_pause_ms(pause_ms: u32) -> Self {
        Self {
            pause_ms,
            onset_ms: 160,
            over_ms: 240,
            trail_ms: 120,
            lead_ms: 320,
        }
    }

    /// Remaining silence wait after the detector's silence edge, which already waited `trail_ms`.
    #[must_use]
    pub const fn wait_ms(self) -> u32 {
        self.pause_ms.saturating_sub(self.trail_ms)
    }
}

/// Edge emitted by [`VoiceGate`] when the owner starts or stops speaking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadEdge {
    Speech,
    Silence,
}

/// Speech/silence hysteresis gate driven by frame probabilities (`0.0..=1.0`); counts frame durations with no clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceGate {
    turns: Turns,
    open: bool,
    run_ms: u32,
}

impl VoiceGate {
    const SILENCE_BELOW: f32 = 0.35;
    const SPEECH_IDLE: f32 = 0.50;
    const SPEECH_BARGE_IN: f32 = 0.80;

    /// Creates a closed gate configured with `turns`.
    #[must_use]
    pub const fn new(turns: Turns) -> Self {
        Self {
            turns,
            open: false,
            run_ms: 0,
        }
    }

    /// Whether the gate is currently open (owner speaking).
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Resets the gate to closed silence.
    pub const fn reset(&mut self) {
        self.open = false;
        self.run_ms = 0;
    }

    /// Feeds one detector frame's speech `probability` lasting `frame_ms` while `playing` indicates TTS output.
    pub fn feed(&mut self, probability: f32, frame_ms: u32, playing: bool) -> Option<VadEdge> {
        let (matched, edge, held) = if self.open {
            (
                probability < Self::SILENCE_BELOW,
                VadEdge::Silence,
                self.turns.trail_ms,
            )
        } else {
            let bar = if playing {
                Self::SPEECH_BARGE_IN
            } else {
                Self::SPEECH_IDLE
            };
            let need = if playing {
                self.turns.over_ms
            } else {
                self.turns.onset_ms
            };
            (probability >= bar, VadEdge::Speech, need)
        };
        self.run_ms = if matched {
            self.run_ms.saturating_add(frame_ms)
        } else {
            0
        };
        if self.run_ms < held {
            return None;
        }
        self.open = !self.open;
        self.run_ms = 0;
        Some(edge)
    }
}

/// Call audio level for the voice bird and waveform: `0..=1`, fast attack, smooth decay, at most 20 updates/s.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct VoiceMeter {
    value: f32,
    told: f32,
    since_ms: u32,
}

impl VoiceMeter {
    const MIN_STEP_MS: u32 = 50;
    const MIN_DELTA: f32 = 0.02;
    const DECAY_PER_SEC: f32 = 1.5;

    /// Current smoothed level.
    #[must_use]
    pub const fn value(&self) -> f32 {
        self.value
    }

    /// Resets the meter to silence.
    pub const fn reset(&mut self) {
        self.value = 0.0;
        self.told = 0.0;
        self.since_ms = 0;
    }

    /// Takes one audio frame's `rms` and duration `frame_ms`, returning a new level when throttled delta is met.
    pub fn take(&mut self, rms: f32, frame_ms: u32) -> Option<f32> {
        let secs = f32::from(u16::try_from(frame_ms).unwrap_or(u16::MAX)) / 1000.0;
        let loud = if rms > 0.0 {
            ((20.0 * rms.log10() + 50.0) / 50.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.value = if loud >= self.value {
            loud
        } else {
            (self.value - Self::DECAY_PER_SEC * secs).max(loud)
        };
        self.since_ms = self.since_ms.saturating_add(frame_ms);
        if self.since_ms < Self::MIN_STEP_MS || (self.value - self.told).abs() < Self::MIN_DELTA {
            return None;
        }
        self.since_ms = 0;
        self.told = self.value;
        Some(self.value)
    }
}

mod machine;
mod reply;

pub use machine::{TurnCommand, TurnEvent, TurnMachine, TurnSnapshot};

#[cfg(test)]
mod reply_tests;
#[cfg(test)]
mod tests;
