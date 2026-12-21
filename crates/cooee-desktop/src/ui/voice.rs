//! Voice dictation (`mic`) and live persona call (`call`) driven by `cooee_core::voice::Voice` and macOS
//! speech synthesis (`/usr/bin/say`) for spoken call replies.

use std::process::{Child, Command, Stdio};
use std::time::Instant;

use cooee_core::voice::{Effect as VoiceEffect, Event as VoiceEvent, Heard as VoiceHeard, Voice};
use cooee_core::{Item, Via};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use super::Desk;
use super::now_ms;
use super::style::{color, dot};
use crate::model::lane::elapsed;

/// Voice state held by [`Desk`]: core's pure [`Voice`] reducer plus the macOS speech handle.
#[derive(Default)]
pub struct VoiceUi {
    voice: Voice,
    dictation_started: Option<Instant>,
    speaker: Option<Child>,
}

impl Drop for VoiceUi {
    fn drop(&mut self) {
        self.hush();
    }
}

impl VoiceUi {
    pub(crate) fn set_thread(&mut self, thread: Option<String>, working: bool) {
        if self.voice.thread != thread && self.voice.call.is_some() {
            self.end_call();
        }
        self.voice.thread = thread;
        self.voice.working = working;
    }

    pub(crate) fn set_working(&mut self, working: bool) {
        self.voice.working = working;
    }

    #[must_use]
    pub(crate) const fn dictating(&self) -> bool {
        self.voice.dictation.is_some()
    }

    #[must_use]
    pub(crate) const fn in_call(&self) -> bool {
        self.voice.call.is_some()
    }

    /// Cancels an active dictation without sending.
    pub(crate) fn cancel_dictation(&mut self) {
        self.voice.dictation = None;
        self.dictation_started = None;
    }

    /// Ends any active call and silences speech.
    pub(crate) fn end_call(&mut self) {
        if self.voice.call.is_some() {
            let effects = self.voice.reduce(VoiceEvent::End);
            self.run_audio(&effects);
        } else {
            self.hush();
        }
    }

    /// Polls whether `/usr/bin/say` finished speaking, returning `true` if call state changed.
    pub(crate) fn poll_speaker(&mut self) -> bool {
        let done = self
            .speaker
            .as_mut()
            .is_some_and(|c| c.try_wait().ok().flatten().is_some());
        if done {
            self.speaker = None;
            let _ = self.voice.reduce(VoiceEvent::Spoken);
            return true;
        }
        false
    }

    fn hush(&mut self) {
        if let Some(mut child) = self.speaker.take() {
            child.kill().ok();
            child.wait().ok();
        }
    }

    fn speak(&mut self, text: &str) {
        self.hush();
        if text.trim().is_empty() {
            let _ = self.voice.reduce(VoiceEvent::Spoken);
            return;
        }
        if let Ok(child) = Command::new("/usr/bin/say")
            .arg("--")
            .arg(text)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            self.speaker = Some(child);
        } else {
            let _ = self.voice.reduce(VoiceEvent::Spoken);
        }
    }

    fn run_audio(&mut self, effects: &[VoiceEffect]) {
        for effect in effects {
            match effect {
                VoiceEffect::Speak(text) => self.speak(text),
                VoiceEffect::StopSpeaking | VoiceEffect::Hush => self.hush(),
                _ => {}
            }
        }
    }
}

impl Desk {
    /// Toggles composer dictation (`mic`): starts listening, or stops and sends any dictated text.
    pub(super) fn toggle_mic(&mut self, cx: &mut Context<Self>) {
        if self.chat.is_none() && self.new_chat.is_none() {
            self.error = Some("Pick a chat or click + before using the mic.".into());
            cx.notify();
            return;
        }
        if self.voice.dictating() {
            let draft = self.composer.text().trim().to_owned();
            if !draft.is_empty() {
                let _ = self.voice.voice.reduce(VoiceEvent::Heard(VoiceHeard {
                    settled: draft,
                    pending: String::new(),
                }));
            }
            let effects = self.voice.voice.reduce(VoiceEvent::Mic);
            self.voice.dictation_started = None;
            self.apply_voice_effects(effects, cx);
        } else {
            let effects = self.voice.voice.reduce(VoiceEvent::Mic);
            self.voice.dictation_started = Some(Instant::now());
            self.apply_voice_effects(effects, cx);
        }
        cx.notify();
    }

    /// Starts or toggles a live voice call on the open chat (`call`).
    pub(super) fn toggle_call(&mut self, cx: &mut Context<Self>) {
        let Some(chat) = self.chat.as_ref() else {
            self.error = Some("Pick a chat to start a call.".into());
            cx.notify();
            return;
        };
        self.voice
            .set_thread(Some(chat.thread.clone()), chat.queues());
        let event = if self.voice.in_call() {
            VoiceEvent::End
        } else {
            VoiceEvent::Start(now_ms())
        };
        let effects = self.voice.voice.reduce(event);
        self.apply_voice_effects(effects, cx);
        cx.notify();
    }

    /// Feeds an incoming thread item into the active call so agent replies are spoken aloud.
    pub(super) fn voice_on_item(&mut self, item: Item, cx: &mut Context<Self>) {
        if self.voice.in_call() {
            let effects = self.voice.voice.reduce(VoiceEvent::Item(Box::new(item)));
            self.apply_voice_effects(effects, cx);
        }
    }

    fn apply_voice_effects(&mut self, effects: Vec<VoiceEffect>, cx: &mut Context<Self>) {
        self.voice.run_audio(&effects);
        for effect in effects {
            match effect {
                VoiceEffect::Send(text) => {
                    let _ = self
                        .composer
                        .submit_for(self.chat.is_some(), self.new_chat.is_some());
                    self.send(text, Vec::new(), Some(Via::Voice), cx);
                }
                VoiceEffect::Say { text, .. } => {
                    self.send(text, Vec::new(), Some(Via::Voice), cx);
                }
                _ => {}
            }
        }
    }

    /// Renders the live call banner above the chat when a call is active.
    pub(super) fn call_bar_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let call = self.voice.voice.call.as_ref()?;
        let p = self.palette;
        let secs = now_ms().saturating_sub(call.started) / 1000;
        let status = if call.speaking.is_some() {
            format!("In call · speaking · {}", elapsed(secs))
        } else if call.muted {
            format!("In call · muted · {}", elapsed(secs))
        } else {
            format!("In call · listening · {}", elapsed(secs))
        };
        Some(
            div()
                .mt(px(8.))
                .px(px(14.))
                .py(px(10.))
                .rounded(px(14.))
                .bg(color(p.card))
                .border_1()
                .border_color(color(p.green))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(dot(p.green, 8.))
                        .child(div().font_weight(FontWeight::MEDIUM).child(status)),
                )
                .child(self.call_controls(call.muted, call.speaker, cx))
                .into_any_element(),
        )
    }

    fn call_controls(&self, muted: bool, speaker: bool, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let btn = |id: &'static str, label: &'static str, accent: u32| {
            div()
                .id(id)
                .px(px(10.))
                .py(px(4.))
                .rounded(px(8.))
                .border_1()
                .border_color(color(p.edge))
                .text_size(px(13.))
                .text_color(color(accent))
                .child(label)
        };
        div()
            .flex()
            .gap(px(8.))
            .child(
                btn(
                    "call-mute",
                    if muted { "Unmute" } else { "Mute" },
                    p.foreground,
                )
                .on_click(cx.listener(|desk, _, _, cx| {
                    let eff = desk.voice.voice.reduce(VoiceEvent::Mute);
                    desk.apply_voice_effects(eff, cx);
                    cx.notify();
                })),
            )
            .child(
                btn(
                    "call-speaker",
                    if speaker { "Speaker on" } else { "Speaker" },
                    p.foreground,
                )
                .on_click(cx.listener(|desk, _, _, cx| {
                    let eff = desk.voice.voice.reduce(VoiceEvent::Speaker);
                    desk.apply_voice_effects(eff, cx);
                    cx.notify();
                })),
            )
            .child(
                btn("call-end", "End call", p.red).on_click(cx.listener(|desk, _, _, cx| {
                    desk.voice.end_call();
                    cx.notify();
                })),
            )
    }

    /// Renders the dictation status strip above the composer while `mic` is active.
    pub(super) fn dictation_bar_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.voice.dictating() {
            return None;
        }
        let p = self.palette;
        let secs = self
            .voice
            .dictation_started
            .map_or(0, |s| s.elapsed().as_secs());
        Some(
            div()
                .mb(px(8.))
                .px(px(14.))
                .py(px(8.))
                .rounded(px(14.))
                .bg(color(p.card))
                .border_1()
                .border_color(color(p.red))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(13.))
                        .child(dot(p.red, 8.))
                        .child(format!(
                            "Dictating {} · speak or type, then Send",
                            elapsed(secs)
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .text_size(px(13.))
                        .child(
                            div()
                                .id("mic-cancel")
                                .text_color(color(p.mute))
                                .child("Cancel")
                                .on_click(cx.listener(|desk, _, _, cx| {
                                    desk.voice.cancel_dictation();
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("mic-send")
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(p.lead))
                                .child("Stop & Send")
                                .on_click(cx.listener(|desk, _, _, cx| desk.toggle_mic(cx))),
                        ),
                )
                .into_any_element(),
        )
    }
}
