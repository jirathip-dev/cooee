mod popovers;

use cooee_proto::Via;
use gpui::{
    AnyElement, AppContext, Context, Div, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::app::Desk;
use crate::features::chat::draft::{Composer, Right, Sent, SubmitOutcome};
use crate::shared::style::{Tip, color, mic, waveform};

impl Desk {
    pub(crate) fn composer_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let field = self.draft_field();
        let pill = div()
            .flex()
            .items_center()
            .gap(px(7.))
            .min_w_0()
            .min_h(px(48.))
            .px(px(7.))
            .py(px(5.))
            .rounded(px(24.))
            .bg(color(p.card))
            .border_1()
            .border_color(color(p.edge))
            .child(self.composer_menu_button(cx))
            .child(
                field
                    .id("composer-field")
                    .overflow_y_scroll()
                    .track_scroll(&self.chat.composer.scroll)
                    .min_w_0()
                    .flex_1()
                    .text_size(px(16.))
                    .on_click(cx.listener(|desk, _, _, cx| {
                        desk.search.close();
                        desk.chat.secrets.active = None;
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

    fn composer_menu_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        div()
            .id("composer-menu")
            .size(px(36.))
            .flex_none()
            .flex()
            .justify_center()
            .items_center()
            .aria_label("Attachments and commands")
            .cursor_pointer()
            .font_weight(FontWeight::LIGHT)
            .text_size(px(20.))
            .text_color(color(if self.chat.composer.menu {
                p.lead
            } else {
                p.foreground
            }))
            .child("+")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.chat.composer.menu = !desk.chat.composer.menu;
                desk.chat.composer.models = None;
                cx.notify();
            }))
    }

    fn draft_field(&self) -> Div {
        let p = self.palette;
        let name = self.target_name();
        let typed = self.chat.composer.draft.text();
        let placeholder = match name {
            Some(ref n) => Composer::placeholder(n),
            None => "Pick a chat or press + to start a new one".into(),
        };
        if typed.is_empty() {
            div()
                .min_w_0()
                .truncate()
                .text_color(color(p.mute))
                .child(placeholder)
        } else {
            div().min_w_0().max_h(px(138.)).child(format!("{typed}▏"))
        }
    }

    fn target_name(&self) -> Option<String> {
        self.chat
            .open
            .as_ref()
            .map(|c| c.name.clone())
            .filter(|n| !n.is_empty())
            .or_else(|| {
                let id = self.chat.new.as_ref()?;
                self.home
                    .sidebar
                    .pinned
                    .iter()
                    .find(|pin| &pin.id == id)
                    .map(|pin| pin.name.clone())
                    .or_else(|| {
                        self.home
                            .data
                            .as_ref()?
                            .personas
                            .iter()
                            .find(|p| &p.persona.id == id)
                            .map(|p| p.persona.name.clone())
                    })
            })
    }

    fn composer_right(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.chat.composer.draft.right() {
            Right::Mic => div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .child(self.mic_button(cx))
                .child(self.call_button(cx))
                .into_any_element(),
            Right::Send => self
                .accent_circle()
                .id("send")
                .aria_label("Send")
                .child("↑")
                .text_size(px(19.))
                .font_weight(FontWeight::SEMIBOLD)
                .on_click(cx.listener(|desk, _, _, cx| desk.submit(cx)))
                .into_any_element(),
        }
    }

    fn accent_circle(&self) -> Div {
        div()
            .size(px(34.))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(color(self.chat_accent()))
            .text_color(color(self.palette.background))
    }

    fn mic_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let (label, tone) = if self.voice.dictating() {
            ("Stop dictation", p.red)
        } else {
            ("Dictate", p.mute)
        };
        div()
            .id("mic")
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .aria_label(label)
            .tooltip(move |_, cx| cx.new(|_| Tip(label, p)).into())
            .child(mic(tone))
            .on_click(cx.listener(|desk, _, _, cx| desk.toggle_mic(cx)))
    }

    fn call_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let (label, mark) = if self.voice.in_call() {
            let stop = div().size(px(11.)).rounded(px(2.)).bg(color(p.background));
            ("End voice call", stop)
        } else {
            ("Start voice call", waveform(p.background))
        };
        self.accent_circle()
            .id("call")
            .aria_label(label)
            .tooltip(move |_, cx| cx.new(|_| Tip(label, p)).into())
            .child(mark)
            .on_click(cx.listener(|desk, _, _, cx| desk.toggle_call(cx)))
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let has_chat = self.chat.open.is_some();
        let has_new = self.chat.new.is_some();
        match self.chat.composer.draft.submit_for(has_chat, has_new) {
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

    pub(crate) fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if self.link.is_none() {
            return self.connect_key(event, cx);
        }
        if let Some(key_id) = self.chat.secrets.active.clone() {
            return self.secret_key(key_id, event, cx);
        }
        if self.search_key(event, cx) {
            return;
        }
        match k.key.as_str() {
            "enter" if k.modifiers.shift => self.chat.composer.draft.insert("\n"),
            "enter" => return self.submit(cx),
            "backspace" => self.chat.composer.draft.backspace(),
            "escape" => {
                self.portrait.profile = false;
                self.error = None;
                self.chat.composer.menu = false;
                self.chat.composer.models = None;
            }
            "v" if k.modifiers.platform => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    self.chat.composer.draft.insert(&text);
                }
            }
            _ if k.modifiers.platform || k.modifiers.control => return,
            _ => match &k.key_char {
                Some(ch) => self.chat.composer.draft.insert(ch),
                None => return,
            },
        }
        self.chat.composer.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn secret_key(&mut self, key_id: (String, u64), event: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let entry = self.chat.secrets.typed.entry(key_id).or_default();
        match k.key.as_str() {
            "escape" => self.chat.secrets.active = None,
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
