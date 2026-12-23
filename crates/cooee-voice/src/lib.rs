#![forbid(unsafe_code)]

#[cfg(test)]
use cooee_proto::action;
use cooee_proto::{BirdSpecies, Body, Item, Via};

pub mod audio;
mod call;
pub mod note;
mod plain;
pub mod speech;
pub mod spoken;
pub mod store;
#[cfg(test)]
mod tests;
pub mod turns;

pub use audio::{
    BirdSound, BirdTouch, HapticCue, HatchBeat, bird_haptic_cue, synthesize_bird_sound,
};
pub use call::{Call, Line, Part};
pub use note::{
    SlideAction, VoiceNoteMeta, parse_voice_note, voice_mm_ss, voice_note_clock,
    voice_note_filename, voice_note_slide,
};
pub use plain::plain;
pub use speech::{DEFAULT_SPEECH_REPO, SpeechCatalog, SpeechPick, SpeechVariant, TtsVoice};
pub use spoken::{SentenceStream, SpokenLine, VoiceEngine, spoken_line};
pub use store::SpeechStore;
pub use turns::{
    TurnCommand, TurnEvent, TurnMachine, TurnSnapshot, Turns, VadEdge, VoiceGate, VoiceMeter,
};

/// What dictation has heard so far: the settled words and the words still forming.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Heard {
    /// Words the recogniser won't change.
    pub settled: String,
    /// Words still forming.
    pub pending: String,
}

impl Heard {
    /// Both, joined by a space.
    #[must_use]
    pub fn text(&self) -> String {
        [self.settled.as_str(), self.pending.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// How loud the voice is, 0 silent … 1 loud: each buffer's RMS on a log scale, risen to at once, fallen from slowly.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Level(f32);

impl Level {
    /// The level now.
    #[must_use]
    pub const fn level(self) -> f32 {
        self.0
    }

    /// Takes a buffer's `rms`: the new level.
    pub fn heard(&mut self, rms: f32) -> f32 {
        let loud = ((20.0 * rms.max(1e-6).log10() + 50.0) / 40.0).clamp(0.0, 1.0);
        self.0 = if loud > self.0 {
            loud
        } else {
            self.0 * 0.6 + loud * 0.4
        };
        self.0
    }
}

/// The composer's dictation: what it heard so far and how loud.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dictation {
    /// What it heard.
    pub heard: Heard,
    /// The voice level.
    pub level: f32,
}

/// A call with the thread's persona: when it began, what was said since and the call screen's toggles.
#[derive(Debug, Clone, PartialEq)]
pub struct Calling {
    /// When it began, in Unix milliseconds.
    pub started: u64,
    /// The thread's items since, each once (its newest version).
    pub items: Vec<Item>,
    /// The reply being spoken.
    pub speaking: Option<String>,
    /// The mic is off.
    pub muted: bool,
    /// Speaking through the loudspeaker.
    pub speaker: bool,
    /// The call screen is up.
    pub shown: bool,
    /// The voice level.
    pub level: f32,
}

impl Calling {
    /// A call begun at `started`.
    #[must_use]
    pub const fn new(started: u64) -> Self {
        Self {
            started,
            items: Vec::new(),
            speaking: None,
            muted: false,
            speaker: false,
            shown: true,
            level: 0.0,
        }
    }
}

/// One chat's voice: its thread (none: not a thread yet), whether a turn is working, its dictation and its call.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Voice {
    /// The thread the chat shows.
    pub thread: Option<String>,
    /// A turn is working: a said line queues.
    pub working: bool,
    /// The composer's dictation.
    pub dictation: Option<Dictation>,
    /// The call.
    pub call: Option<Calling>,
}

/// What the owner or the audio did.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Mic,
    Heard(Heard),
    Level(f32),
    Start(u64),
    Said(String),
    Spoken,
    Mute,
    Speaker,
    Shown(bool),
    End,
    Item(Box<Item>),
}

/// What the app's audio and client do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Dictate,
    StopDictating,
    Hear,
    StopHearing,
    Meter,
    StopMeter,
    Send(String),
    Say {
        thread: String,
        text: String,
        queue: bool,
    },
    Speak(String),
    StopSpeaking,
    Hush,
    Speaker(bool),
}

impl Voice {
    /// Takes `event`: the effects to run.
    pub fn reduce(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Mic => self.mic(),
            Event::Heard(heard) => {
                if let Some(d) = &mut self.dictation {
                    d.heard = heard;
                }
                Vec::new()
            }
            Event::Level(level) => {
                if let Some(d) = &mut self.dictation {
                    d.level = level;
                }
                if let Some(c) = &mut self.call {
                    c.level = level;
                }
                Vec::new()
            }
            Event::Item(item) => self.reply(*item),
            call => self.call(call),
        }
    }

    fn mic(&mut self) -> Vec<Effect> {
        let Some(d) = self.dictation.take() else {
            self.dictation = Some(Dictation::default());
            return vec![Effect::Dictate, Effect::Meter];
        };
        let said = d.heard.text();
        let mut out = vec![Effect::StopDictating, Effect::StopMeter];
        if !said.is_empty() {
            out.push(Effect::Send(said));
        }
        out
    }

    fn call(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Start(_) if self.call.is_some() => self.toggle(&Event::Shown(true)),
            Event::Start(now) if self.thread.is_some() => {
                self.call = Some(Calling::new(now));
                vec![Effect::Hear, Effect::Meter]
            }
            Event::Said(text) => self
                .thread
                .clone()
                .map(|thread| Effect::Say {
                    thread,
                    text,
                    queue: self.working,
                })
                .into_iter()
                .collect(),
            Event::Spoken => {
                if let Some(c) = &mut self.call {
                    c.speaking = None;
                }
                Vec::new()
            }
            Event::End => {
                self.call = None;
                vec![
                    Effect::StopHearing,
                    Effect::StopSpeaking,
                    Effect::StopMeter,
                    Effect::Hush,
                ]
            }
            other => self.toggle(&other),
        }
    }

    fn toggle(&mut self, event: &Event) -> Vec<Effect> {
        let Some(c) = &mut self.call else {
            return Vec::new();
        };
        match event {
            Event::Mute => {
                c.muted = !c.muted;
                vec![if c.muted {
                    Effect::StopHearing
                } else {
                    Effect::Hear
                }]
            }
            Event::Speaker => {
                c.speaker = !c.speaker;
                vec![Effect::Speaker(c.speaker)]
            }
            Event::Shown(shown) => {
                c.shown = *shown;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn reply(&mut self, item: Item) -> Vec<Effect> {
        let Some(c) = &mut self.call else {
            return Vec::new();
        };
        let new = !c.items.iter().any(|i| i.id == item.id);
        c.items.retain(|i| i.id != item.id);
        let text = match (&item.body, new) {
            (Body::Agent { text, .. }, true) => Some(plain(text)),
            _ => None,
        };
        c.items.push(item);
        let Some(text) = text else {
            return Vec::new();
        };
        c.speaking = Some(text.clone());
        vec![Effect::Speak(text)]
    }
}
