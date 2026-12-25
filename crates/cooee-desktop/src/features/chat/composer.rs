mod popovers;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Stateful, StatefulInteractiveElement, Styled, StyledText, Window,
    div, px,
};

use crate::app::Desk;
use crate::features::chat::draft::{Composer, Sent, SubmitOutcome};
use crate::features::chat::state::Chat;
use crate::shared::style::{color, floating};

const CARET: char = '▏';

impl Desk {
    pub(crate) fn composer_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let field = self.draft_field();
        let pill = floating(p)
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .min_h(px(50.))
            .px(px(7.))
            .py(px(7.))
            .rounded(px(25.))
            .child(Self::composer_menu_button(cx))
            .child(
                field
                    .id("composer-field")
                    .overflow_y_scroll()
                    .track_scroll(&self.chat.composer.scroll)
                    .min_w_0()
                    .flex_1()
                    .text_size(px(15.))
                    .on_click(cx.listener(|desk, _, _, cx| {
                        desk.search.close();
                        desk.chat.secrets.active = None;
                        cx.notify();
                    })),
            )
            .child(self.composer_right(cx));
        div()
            .children(self.composer_menu_view(cx))
            .children(self.model_picker_view(cx))
            .children(self.slash_list(cx))
            .children(self.attached_strip_view(cx))
            .child(pill)
            .into_any_element()
    }

    fn composer_menu_button(cx: &mut Context<Self>) -> Stateful<Div> {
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
            let caret = typed.len()..typed.len() + CARET.len_utf8();
            let look = HighlightStyle {
                color: Some(color(self.chat_bubble())),
                ..HighlightStyle::default()
            };
            div()
                .min_w_0()
                .max_h(px(138.))
                .child(StyledText::new(format!("{typed}{CARET}")).with_highlights([(caret, look)]))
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
        let working = self.chat.open.as_ref().is_some_and(Chat::queues);
        let empty = self.chat.composer.draft.is_empty();
        let circle = div()
            .size(px(36.))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(color(self.chat_bubble()))
            .text_color(color(self.palette.on_bubble()));
        let go = if empty && working {
            let square = div().size(px(11.)).rounded(px(2.));
            circle
                .id("stop")
                .aria_label("Stop")
                .child(square.bg(color(self.palette.on_bubble())))
                .on_click(cx.listener(|desk, _, _, cx| desk.stop(cx)))
        } else {
            circle
                .id("send")
                .aria_label("Send")
                .when(empty, |d| d.opacity(0.45))
                .text_size(px(19.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("↑")
                .on_click(cx.listener(|desk, _, _, cx| desk.submit(cx)))
        };
        go.into_any_element()
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let has_chat = self.chat.open.is_some();
        let has_new = self.chat.new.is_some();
        match self.chat.composer.draft.submit_for(has_chat, has_new) {
            SubmitOutcome::NoTarget => {
                self.error = Some("Pick a chat or click + to start a new one.".into());
            }
            SubmitOutcome::Send(Sent::Text { text, files }) => {
                self.send(text, files, cx);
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
