use crate::spoken::{SentenceStream, SpokenLine, VoiceEngine};

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "explicit orthogonal flags matching VoiceTurn.State"
)]
/// Snapshot of a voice v2 call turn machine.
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

/// Input event to [`TurnMachine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnEvent {
    Speech,
    Silence,
    Elapsed(u64),
    SegmentReady,
    TakeFinished {
        spoke_text: bool,
    },
    Delta(String),
    AgentReply(String),
    TurnIdle,
    TurnBlocked(bool),
    PlaybackDrained,
    Interrupted,
    ConfigureSpeech {
        languages: Vec<String>,
        engine: VoiceEngine,
        voice: Option<String>,
    },
    Reply(String),
    Finished,
    Ready(bool),
    Mute(bool),
    Failed(String),
    Stop,
}

/// Side-effect command emitted by [`TurnMachine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnCommand {
    Hush,
    Play(String),
    Speak(SpokenLine),
    SchedulePause { delay_ms: u32, generation: u64 },
    CancelPause,
    Take { use_whisper: bool },
    TakeSegment { use_whisper: bool },
    Discard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ActiveReply {
    pub(super) id: u64,
    pub(super) suppressed: bool,
    pub(super) streamed_any: bool,
    pub(super) voiced: bool,
    pub(super) deferred_deltas: String,
}

/// Pure clock-driven turn reducer for VAD edges, pause timers, barge-in, and streaming reply arbitration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnMachine {
    pub(super) state: TurnSnapshot,
    pub(super) chunker: SentenceStream,
    next_reply_id: u64,
    pub(super) active_reply: Option<ActiveReply>,
    pub(super) playing_reply_id: Option<u64>,
    pub(super) audio_playing: bool,
    pub(super) deferred_reply: Vec<SpokenLine>,
    pub(super) blocked: bool,
    pub(super) answering: bool,
    pub(super) spared_takes: u32,
}

impl TurnMachine {
    /// Creates a turn machine waiting `wait_ms` after a silence edge before taking the utterance.
    #[must_use]
    pub fn new(wait_ms: u32) -> Self {
        Self {
            state: TurnSnapshot {
                wait_ms,
                speaking: false,
                waiting: false,
                playing: false,
                muted: false,
                model_ready: false,
                generation: 0,
                pending_takes: 0,
                failure: None,
            },
            chunker: SentenceStream::new(vec!["en".to_owned()], VoiceEngine::Kokoro, None),
            next_reply_id: 0,
            active_reply: None,
            playing_reply_id: None,
            audio_playing: false,
            deferred_reply: Vec::new(),
            blocked: false,
            answering: false,
            spared_takes: 0,
        }
    }

    /// Current state snapshot.
    #[must_use]
    pub const fn snapshot(&self) -> &TurnSnapshot {
        &self.state
    }

    /// Reduces one [`TurnEvent`] into deterministic [`TurnCommand`]s.
    pub fn reduce(&mut self, event: TurnEvent) -> Vec<TurnCommand> {
        match event {
            TurnEvent::Speech if !self.state.muted => self.on_speech(),
            TurnEvent::Silence if self.state.speaking && !self.state.waiting => {
                self.state.waiting = true;
                vec![TurnCommand::SchedulePause {
                    delay_ms: self.state.wait_ms,
                    generation: self.state.generation,
                }]
            }
            TurnEvent::Elapsed(generation)
                if self.state.waiting && generation == self.state.generation =>
            {
                self.state.speaking = false;
                self.state.waiting = false;
                self.add_take();
                vec![TurnCommand::Take {
                    use_whisper: self.state.model_ready,
                }]
            }
            TurnEvent::SegmentReady if !self.state.muted => {
                self.add_take();
                vec![TurnCommand::TakeSegment {
                    use_whisper: self.state.model_ready,
                }]
            }
            TurnEvent::TakeFinished { spoke_text } => self.on_take_finished(spoke_text),
            TurnEvent::Delta(delta) => self.on_delta(&delta),
            TurnEvent::AgentReply(markdown) => self.on_agent_reply(&markdown),
            TurnEvent::TurnIdle => self.on_turn_idle(),
            TurnEvent::TurnBlocked(blocked) => self.on_turn_blocked(blocked),
            TurnEvent::PlaybackDrained => {
                self.audio_playing = false;
                self.finish_playing_if_drained();
                Vec::new()
            }
            other => self.control(other),
        }
    }

    fn on_speech(&mut self) -> Vec<TurnCommand> {
        self.state.failure = None;
        if !self.blocked && !self.state.speaking {
            self.answering = false;
        }
        self.state.generation = self.state.generation.wrapping_add(1);
        self.state.speaking = true;
        self.state.waiting = false;
        let current_owns_playback = !self.blocked
            && self
                .active_reply
                .as_ref()
                .is_some_and(|r| r.voiced || self.playing_reply_id == Some(r.id));
        if current_owns_playback {
            if let Some(reply) = &mut self.active_reply {
                reply.suppressed = true;
                reply.deferred_deltas.clear();
                reply.streamed_any = false;
            }
            self.chunker.reset();
        }
        let hush = self.state.playing;
        self.stop_playback_state();
        let mut out = vec![TurnCommand::CancelPause];
        if hush {
            out.push(TurnCommand::Hush);
        }
        out
    }

    const fn add_take(&mut self) {
        self.state.pending_takes = self.state.pending_takes.saturating_add(1);
        if self.answering {
            self.spared_takes = self.spared_takes.saturating_add(1);
        }
    }

    fn on_take_finished(&mut self, spoke_text: bool) -> Vec<TurnCommand> {
        self.state.pending_takes = self.state.pending_takes.saturating_sub(1);
        let spared = self.spared_takes > 0;
        self.spared_takes = self.spared_takes.saturating_sub(1);
        if spoke_text && !spared {
            self.suppress_active_and_deferred();
            return Vec::new();
        }
        self.resume_deferred_if_idle()
    }

    fn control(&mut self, event: TurnEvent) -> Vec<TurnCommand> {
        match event {
            TurnEvent::ConfigureSpeech {
                languages,
                engine,
                voice,
            } => {
                let langs = if languages.is_empty() {
                    vec!["en".to_owned()]
                } else {
                    languages
                };
                self.chunker = SentenceStream::new(langs, engine, voice);
                Vec::new()
            }
            TurnEvent::Ready(ready) => {
                self.state.model_ready = ready;
                Vec::new()
            }
            TurnEvent::Reply(text) if !self.state.speaking => {
                let id = self.alloc_reply_id();
                self.state.failure = None;
                self.state.playing = true;
                self.audio_playing = true;
                self.playing_reply_id = Some(id);
                vec![TurnCommand::Play(text)]
            }
            TurnEvent::Finished => {
                self.stop_playback_state();
                Vec::new()
            }
            TurnEvent::Mute(mute) => self.on_mute(mute),
            TurnEvent::Interrupted => self.on_interrupted(),
            TurnEvent::Failed(reason) => self.on_failed(reason),
            TurnEvent::Stop => self.on_stop(),
            _ => Vec::new(),
        }
    }

    fn on_mute(&mut self, mute: bool) -> Vec<TurnCommand> {
        self.state.muted = mute;
        if !mute {
            return Vec::new();
        }
        let mut out = self.clear();
        out.extend(self.resume_deferred_if_idle());
        out
    }

    fn on_interrupted(&mut self) -> Vec<TurnCommand> {
        self.suppress_active_and_deferred();
        self.state.failure = None;
        self.stop_playback_state();
        let mut out = self.clear();
        out.push(TurnCommand::Hush);
        out
    }

    fn on_failed(&mut self, reason: String) -> Vec<TurnCommand> {
        self.state.failure = Some(reason);
        self.suppress_active_and_deferred();
        self.stop_playback_state();
        let mut out = self.clear();
        out.push(TurnCommand::Hush);
        out.extend(self.resume_deferred_if_idle());
        out
    }

    fn on_stop(&mut self) -> Vec<TurnCommand> {
        self.state.failure = None;
        self.active_reply = None;
        self.deferred_reply.clear();
        self.blocked = false;
        self.answering = false;
        self.chunker.reset();
        self.stop_playback_state();
        let mut out = self.clear();
        out.push(TurnCommand::Hush);
        out
    }

    const fn stop_playback_state(&mut self) {
        self.state.playing = false;
        self.audio_playing = false;
        self.playing_reply_id = None;
    }

    pub(super) const fn alloc_reply_id(&mut self) -> u64 {
        self.next_reply_id = self.next_reply_id.wrapping_add(1);
        self.next_reply_id
    }

    fn clear(&mut self) -> Vec<TurnCommand> {
        self.state.generation = self.state.generation.wrapping_add(1);
        self.state.waiting = false;
        self.state.speaking = false;
        self.state.pending_takes = 0;
        self.spared_takes = 0;
        vec![TurnCommand::CancelPause, TurnCommand::Discard]
    }
}
