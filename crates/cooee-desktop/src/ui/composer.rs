//! Composer v2's pill (`composer-v2`'s Mac frames): `+` (menu with Attach file and commands), attached file chips,
//! the growing field, the slash list and `/model` picker above it, and interactive `mic` / `call` controls (becoming
//! Send while there is text or attachments). Keys also route to a focused Secret card input when active.

mod popovers;

use cooee_proto::Via;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::Desk;
use super::style::color;
use crate::model::composer::{Composer, Right, Sent, SubmitOutcome};

impl Desk {
    pub(super) fn composer_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let name = self.target_name();
        let typed = self.composer.text();
        let placeholder = match name {
            Some(ref n) => Composer::placeholder(n),
            None => "Pick a chat or press + to start a new one".into(),
        };
        let field = if typed.is_empty() {
            div().text_color(color(p.mute)).child(placeholder)
        } else {
            div().child(format!("{typed}▏"))
        };
        let menu_btn = div()
            .id("composer-menu")
            .font_weight(FontWeight::LIGHT)
            .text_size(px(20.))
            .text_color(color(if self.composer_menu {
                p.lead
            } else {
                p.foreground
            }))
            .child("+")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.composer_menu = !desk.composer_menu;
                desk.model_picker = None;
                cx.notify();
            }));
        let pill = div()
            .flex()
            .items_center()
            .gap(px(18.))
            .min_h(px(56.))
            .px(px(22.))
            .py(px(10.))
            .rounded(px(28.))
            .bg(color(p.card))
            .border_1()
            .border_color(color(p.edge))
            .child(menu_btn)
            .child(
                field
                    .id("composer-field")
                    .flex_1()
                    .text_size(px(16.))
                    .on_click(cx.listener(|desk, _, _, cx| {
                        desk.active_secret = None;
                        cx.notify();
                    })),
            )
            .child(self.composer_right(cx));
        div()
            .pt(px(10.))
            .children(self.dictation_bar_view(cx))
            .children(self.composer_menu_view(cx))
            .children(self.model_picker_view(cx))
            .children(self.slash_list(cx))
            .children(self.attached_strip_view(cx))
            .child(pill)
            .into_any_element()
    }

    fn target_name(&self) -> Option<String> {
        self.chat
            .as_ref()
            .map(|c| c.name.clone())
            .filter(|n| !n.is_empty())
            .or_else(|| {
                let id = self.new_chat.as_ref()?;
                self.sidebar
                    .pinned
                    .iter()
                    .find(|pin| &pin.id == id)
                    .map(|pin| pin.name.clone())
                    .or_else(|| {
                        self.home
                            .as_ref()?
                            .personas
                            .iter()
                            .find(|p| &p.persona.id == id)
                            .map(|p| p.persona.name.clone())
                    })
            })
    }

    fn composer_right(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        match self.composer.right() {
            Right::Mic => {
                let mic_tone = if self.voice.dictating() {
                    p.red
                } else {
                    p.foreground
                };
                let call_tone = if self.voice.in_call() {
                    p.green
                } else {
                    p.foreground
                };
                div()
                    .flex()
                    .gap(px(18.))
                    .text_size(px(14.))
                    .child(
                        div()
                            .id("mic")
                            .text_color(color(mic_tone))
                            .child(if self.voice.dictating() {
                                "stop mic"
                            } else {
                                "mic"
                            })
                            .on_click(cx.listener(|desk, _, _, cx| desk.toggle_mic(cx))),
                    )
                    .child(
                        div()
                            .id("call")
                            .text_color(color(call_tone))
                            .child(if self.voice.in_call() {
                                "end call"
                            } else {
                                "call"
                            })
                            .on_click(cx.listener(|desk, _, _, cx| desk.toggle_call(cx))),
                    )
                    .into_any_element()
            }
            Right::Send => div()
                .id("send")
                .size(px(34.))
                .rounded_full()
                .bg(color(p.lead))
                .text_color(color(0xff_ffff))
                .flex()
                .items_center()
                .justify_center()
                .child("↑")
                .on_click(cx.listener(|desk, _, _, cx| desk.submit(cx)))
                .into_any_element(),
        }
    }

    /// Return's work: a command runs, a message is sent, or the draft stays intact if no chat is selected.
    fn submit(&mut self, cx: &mut Context<Self>) {
        let has_chat = self.chat.is_some();
        let has_new = self.new_chat.is_some();
        match self.composer.submit_for(has_chat, has_new) {
            SubmitOutcome::NoTarget => {
                self.error = Some("Pick a chat or click + to start a new one.".into());
            }
            SubmitOutcome::Send(Sent::Text { text, files }) => {
                let via = (self.voice.in_call() || self.voice.dictating()).then_some(Via::Voice);
                if self.voice.dictating() {
                    self.voice.cancel_dictation();
                }
                self.send(text, files, via, cx);
            }
            SubmitOutcome::Send(Sent::Command("/stop")) => self.stop(cx),
            SubmitOutcome::Send(Sent::Command("/new")) => self.new_chat(),
            SubmitOutcome::Send(Sent::Model(None)) => self.open_model_picker(cx),
            SubmitOutcome::Send(Sent::Model(Some(model))) => self.pick_model(model, cx),
            SubmitOutcome::Empty | SubmitOutcome::Send(Sent::Command(_)) => {}
        }
        cx.notify();
    }

    pub(super) fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if self.link.is_none() {
            return self.connect_key(event, cx);
        }
        if let Some(key_id) = self.active_secret.clone() {
            return self.secret_key(key_id, event, cx);
        }
        match k.key.as_str() {
            "enter" if k.modifiers.shift => self.composer.insert("\n"),
            "enter" => return self.submit(cx),
            "backspace" => self.composer.backspace(),
            "escape" => {
                self.error = None;
                self.composer_menu = false;
                self.model_picker = None;
            }
            "v" if k.modifiers.platform => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    self.composer.insert(&text);
                }
            }
            _ if k.modifiers.platform || k.modifiers.control => return,
            _ => match &k.key_char {
                Some(ch) => self.composer.insert(ch),
                None => return,
            },
        }
        cx.notify();
    }

    fn secret_key(&mut self, key_id: (String, u64), event: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let entry = self.secrets.entry(key_id).or_default();
        match k.key.as_str() {
            "escape" => self.active_secret = None,
            "backspace" => {
                entry.pop();
            }
            "v" if k.modifiers.platform => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    entry.push_str(text.trim_end_matches(['\r', '\n']));
                }
            }
            "enter" => {}
            _ if k.modifiers.platform || k.modifiers.control => return,
            _ => match &k.key_char {
                Some(ch) if !ch.chars().any(char::is_control) => entry.push_str(ch),
                _ => return,
            },
        }
        cx.notify();
    }
}
