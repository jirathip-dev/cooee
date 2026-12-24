use crate::spoken::SpokenLine;

use super::machine::{ActiveReply, TurnCommand, TurnMachine};

impl TurnMachine {
    pub(super) fn on_delta(&mut self, delta: &str) -> Vec<TurnCommand> {
        if self.active_reply.is_none() {
            self.deferred_reply.clear();
            let id = self.alloc_reply_id();
            self.active_reply = Some(ActiveReply {
                id,
                suppressed: false,
                streamed_any: false,
                voiced: false,
                deferred_deltas: String::new(),
            });
        }
        let Some(reply) = &mut self.active_reply else {
            return Vec::new();
        };
        if reply.suppressed {
            return Vec::new();
        }
        if self.state.speaking || self.state.pending_takes > 0 {
            reply.deferred_deltas.push_str(delta);
            return Vec::new();
        }
        let reply_id = reply.id;
        let lines = if reply.deferred_deltas.is_empty() {
            self.chunker.push(delta)
        } else {
            let mut combined = std::mem::take(&mut reply.deferred_deltas);
            combined.push_str(delta);
            self.chunker.push(&combined)
        };
        if lines.is_empty() {
            return Vec::new();
        }
        reply.streamed_any = true;
        reply.voiced = true;
        self.begin_speaking_lines(reply_id, lines)
    }

    pub(super) fn on_agent_reply(&mut self, markdown: &str) -> Vec<TurnCommand> {
        let active = self.active_reply.take();
        let (reply_id, suppressed, streamed_any, buffered) = match active {
            Some(r) => (r.id, r.suppressed, r.streamed_any, r.deferred_deltas),
            None => (self.alloc_reply_id(), false, false, String::new()),
        };
        let mut out = Vec::new();
        if !suppressed {
            if self.state.speaking || self.state.pending_takes > 0 {
                let lines = if streamed_any {
                    self.unspoken(&buffered)
                } else {
                    self.chunker.speak_full(markdown).into_iter().collect()
                };
                if !lines.is_empty() {
                    self.deferred_reply = lines;
                }
            } else {
                let lines = self.unspoken(&buffered);
                if !lines.is_empty() {
                    out.extend(self.begin_speaking_lines(reply_id, lines));
                } else if !streamed_any && let Some(line) = self.chunker.speak_full(markdown) {
                    out.extend(self.begin_speaking_lines(reply_id, vec![line]));
                }
            }
        }
        self.chunker.reset();
        self.finish_playing_if_drained();
        out
    }

    fn unspoken(&mut self, buffered: &str) -> Vec<SpokenLine> {
        let mut lines = self.chunker.push(buffered);
        lines.extend(self.chunker.flush());
        lines
    }

    pub(super) fn on_turn_blocked(&mut self, blocked: bool) -> Vec<TurnCommand> {
        if self.blocked == blocked {
            return Vec::new();
        }
        self.blocked = blocked;
        if blocked {
            self.answering = true;
            self.spared_takes = self.state.pending_takes;
        }
        let id = self.alloc_reply_id();
        if let Some(reply) = &mut self.active_reply {
            reply.id = id;
            reply.voiced = false;
            reply.streamed_any |= reply.suppressed;
            reply.suppressed = false;
        }
        self.finish_playing_if_drained();
        Vec::new()
    }

    pub(super) fn on_turn_idle(&mut self) -> Vec<TurnCommand> {
        self.blocked = false;
        self.active_reply = None;
        self.chunker.reset();
        self.finish_playing_if_drained();
        Vec::new()
    }

    pub(super) fn resume_deferred_if_idle(&mut self) -> Vec<TurnCommand> {
        if self.state.speaking || self.state.pending_takes > 0 || self.state.playing {
            return Vec::new();
        }
        if !self.deferred_reply.is_empty() {
            let lines = std::mem::take(&mut self.deferred_reply);
            let reply_id = self.alloc_reply_id();
            return self.begin_speaking_lines(reply_id, lines);
        }
        let Some(reply) = &mut self.active_reply else {
            return Vec::new();
        };
        if reply.suppressed || reply.deferred_deltas.is_empty() {
            return Vec::new();
        }
        let reply_id = reply.id;
        let buffered = std::mem::take(&mut reply.deferred_deltas);
        let lines = self.chunker.push(&buffered);
        if lines.is_empty() {
            return Vec::new();
        }
        reply.streamed_any = true;
        reply.voiced = true;
        self.begin_speaking_lines(reply_id, lines)
    }

    pub(super) fn begin_speaking_lines(
        &mut self,
        reply_id: u64,
        lines: Vec<SpokenLine>,
    ) -> Vec<TurnCommand> {
        if lines.is_empty() {
            return Vec::new();
        }
        self.state.failure = None;
        self.state.playing = true;
        self.audio_playing = true;
        self.playing_reply_id = Some(reply_id);
        lines.into_iter().map(TurnCommand::Speak).collect()
    }

    pub(super) fn finish_playing_if_drained(&mut self) {
        if self.audio_playing {
            return;
        }
        let active_owns_playback = !self.blocked
            && self
                .active_reply
                .as_ref()
                .is_some_and(|r| !r.suppressed && self.playing_reply_id == Some(r.id));
        if !active_owns_playback {
            self.state.playing = false;
            self.playing_reply_id = None;
        }
    }

    pub(super) fn suppress_active_and_deferred(&mut self) {
        if self.blocked || self.spared_takes > 0 {
            return;
        }
        if let Some(reply) = &mut self.active_reply {
            reply.suppressed = true;
            reply.deferred_deltas.clear();
            reply.streamed_any = false;
        }
        self.deferred_reply.clear();
        self.chunker.reset();
    }
}
