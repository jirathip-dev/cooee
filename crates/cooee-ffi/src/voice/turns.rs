use std::sync::{Arc, Mutex, PoisonError};

use cooee_voice::{self, TurnMachine};

use super::spoken::{SpokenLine, VoiceEngine};

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "flat UniFFI snapshot record mirroring core TurnSnapshot flags"
)]
/// Snapshot of [`TurnEngineHandle`].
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
    TurnBlocked {
        blocked: bool,
    },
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

fn convert_event(event: TurnEvent) -> cooee_voice::TurnEvent {
    match event {
        TurnEvent::Speech => cooee_voice::TurnEvent::Speech,
        TurnEvent::Silence => cooee_voice::TurnEvent::Silence,
        TurnEvent::Elapsed { generation } => cooee_voice::TurnEvent::Elapsed(generation),
        TurnEvent::SegmentReady => cooee_voice::TurnEvent::SegmentReady,
        TurnEvent::TakeFinished { spoke_text } => {
            cooee_voice::TurnEvent::TakeFinished { spoke_text }
        }
        TurnEvent::Delta { text } => cooee_voice::TurnEvent::Delta(text),
        TurnEvent::AgentReply { markdown } => cooee_voice::TurnEvent::AgentReply(markdown),
        TurnEvent::TurnIdle => cooee_voice::TurnEvent::TurnIdle,
        TurnEvent::TurnBlocked { blocked } => cooee_voice::TurnEvent::TurnBlocked(blocked),
        TurnEvent::PlaybackDrained => cooee_voice::TurnEvent::PlaybackDrained,
        TurnEvent::Interrupted => cooee_voice::TurnEvent::Interrupted,
        TurnEvent::ConfigureSpeech {
            languages,
            engine,
            voice,
        } => cooee_voice::TurnEvent::ConfigureSpeech {
            languages,
            engine: engine.into(),
            voice,
        },
        TurnEvent::Reply { text } => cooee_voice::TurnEvent::Reply(text),
        TurnEvent::Finished => cooee_voice::TurnEvent::Finished,
        TurnEvent::Ready { ready } => cooee_voice::TurnEvent::Ready(ready),
        TurnEvent::Mute { muted } => cooee_voice::TurnEvent::Mute(muted),
        TurnEvent::Failed { reason } => cooee_voice::TurnEvent::Failed(reason),
        TurnEvent::Stop => cooee_voice::TurnEvent::Stop,
    }
}

fn convert_command(cmd: cooee_voice::TurnCommand) -> TurnCommand {
    match cmd {
        cooee_voice::TurnCommand::Hush => TurnCommand::Hush,
        cooee_voice::TurnCommand::Play(text) => TurnCommand::Play { text },
        cooee_voice::TurnCommand::Speak(line) => TurnCommand::Speak { line: line.into() },
        cooee_voice::TurnCommand::SchedulePause {
            delay_ms,
            generation,
        } => TurnCommand::SchedulePause {
            delay_ms,
            generation,
        },
        cooee_voice::TurnCommand::CancelPause => TurnCommand::CancelPause,
        cooee_voice::TurnCommand::Take { use_whisper } => TurnCommand::Take { use_whisper },
        cooee_voice::TurnCommand::TakeSegment { use_whisper } => {
            TurnCommand::TakeSegment { use_whisper }
        }
        cooee_voice::TurnCommand::Discard => TurnCommand::Discard,
    }
}
