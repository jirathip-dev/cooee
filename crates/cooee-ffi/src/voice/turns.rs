//! `UniFFI` exports for the pure-Rust call turn reducer (`TurnEngineHandle`).

use std::sync::{Arc, Mutex, PoisonError};

use cooee_core::voice::{self, TurnMachine};

use super::spoken::{SpokenLine, VoiceEngine};

/// Snapshot of [`TurnEngineHandle`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "flat UniFFI snapshot record mirroring core TurnSnapshot flags"
)]
pub struct TurnSnapshot {
    pub wait_ms: u32,
    pub speaking: bool,
    pub waiting: bool,
    pub playing: bool,
    pub muted: bool,
    pub model_ready: bool,
    pub generation: u64,
    pub pending_takes: u32,
    pub failure: Option<String>,
}

/// Input event to [`TurnEngineHandle`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum TurnEvent {
    Speech,
    Silence,
    Elapsed {
        generation: u64,
    },
    SegmentReady,
    TakeFinished {
        spoke_text: bool,
    },
    Delta {
        text: String,
    },
    AgentReply {
        markdown: String,
    },
    TurnIdle,
    PlaybackDrained,
    Interrupted,
    ConfigureSpeech {
        languages: Vec<String>,
        engine: VoiceEngine,
        voice: Option<String>,
    },
    Reply {
        text: String,
    },
    Finished,
    Ready {
        ready: bool,
    },
    Mute {
        muted: bool,
    },
    Failed {
        reason: String,
    },
    Stop,
}

/// Command emitted by [`TurnEngineHandle`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum TurnCommand {
    Hush,
    Play { text: String },
    Speak { line: SpokenLine },
    SchedulePause { delay_ms: u32, generation: u64 },
    CancelPause,
    Take { use_whisper: bool },
    TakeSegment { use_whisper: bool },
    Discard,
}

/// Pure Rust barge-in, pause-timer, and streaming reply arbitration reducer exposed to Swift's `CallModel`.
#[derive(uniffi::Object)]
pub struct TurnEngineHandle(Mutex<TurnMachine>);

#[uniffi::export]
impl TurnEngineHandle {
    #[uniffi::constructor]
    #[must_use]
    pub fn new(wait_ms: u32) -> Arc<Self> {
        Arc::new(Self(Mutex::new(TurnMachine::new(wait_ms))))
    }

    pub fn snapshot(&self) -> TurnSnapshot {
        let s = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .snapshot()
            .clone();
        TurnSnapshot {
            wait_ms: s.wait_ms,
            speaking: s.speaking,
            waiting: s.waiting,
            playing: s.playing,
            muted: s.muted,
            model_ready: s.model_ready,
            generation: s.generation,
            pending_takes: s.pending_takes,
            failure: s.failure,
        }
    }

    #[allow(
        clippy::needless_pass_by_value,
        reason = "UniFFI passes owned enum values"
    )]
    pub fn reduce(&self, event: TurnEvent) -> Vec<TurnCommand> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .reduce(convert_event(event))
            .into_iter()
            .map(convert_command)
            .collect()
    }
}

fn convert_event(event: TurnEvent) -> voice::TurnEvent {
    match event {
        TurnEvent::Speech => voice::TurnEvent::Speech,
        TurnEvent::Silence => voice::TurnEvent::Silence,
        TurnEvent::Elapsed { generation } => voice::TurnEvent::Elapsed(generation),
        TurnEvent::SegmentReady => voice::TurnEvent::SegmentReady,
        TurnEvent::TakeFinished { spoke_text } => voice::TurnEvent::TakeFinished { spoke_text },
        TurnEvent::Delta { text } => voice::TurnEvent::Delta(text),
        TurnEvent::AgentReply { markdown } => voice::TurnEvent::AgentReply(markdown),
        TurnEvent::TurnIdle => voice::TurnEvent::TurnIdle,
        TurnEvent::PlaybackDrained => voice::TurnEvent::PlaybackDrained,
        TurnEvent::Interrupted => voice::TurnEvent::Interrupted,
        TurnEvent::ConfigureSpeech {
            languages,
            engine,
            voice,
        } => voice::TurnEvent::ConfigureSpeech {
            languages,
            engine: engine.into(),
            voice,
        },
        TurnEvent::Reply { text } => voice::TurnEvent::Reply(text),
        TurnEvent::Finished => voice::TurnEvent::Finished,
        TurnEvent::Ready { ready } => voice::TurnEvent::Ready(ready),
        TurnEvent::Mute { muted } => voice::TurnEvent::Mute(muted),
        TurnEvent::Failed { reason } => voice::TurnEvent::Failed(reason),
        TurnEvent::Stop => voice::TurnEvent::Stop,
    }
}

fn convert_command(cmd: voice::TurnCommand) -> TurnCommand {
    match cmd {
        voice::TurnCommand::Hush => TurnCommand::Hush,
        voice::TurnCommand::Play(text) => TurnCommand::Play { text },
        voice::TurnCommand::Speak(line) => TurnCommand::Speak { line: line.into() },
        voice::TurnCommand::SchedulePause {
            delay_ms,
            generation,
        } => TurnCommand::SchedulePause {
            delay_ms,
            generation,
        },
        voice::TurnCommand::CancelPause => TurnCommand::CancelPause,
        voice::TurnCommand::Take { use_whisper } => TurnCommand::Take { use_whisper },
        voice::TurnCommand::TakeSegment { use_whisper } => TurnCommand::TakeSegment { use_whisper },
        voice::TurnCommand::Discard => TurnCommand::Discard,
    }
}
