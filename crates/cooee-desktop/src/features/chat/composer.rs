mod popovers;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, HighlightStyle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Stateful, StatefulInteractiveElement, Styled, StyledText, Window, div, px,
};

use crate::app::{Desk, now_ms};
use crate::features::chat::draft::{Composer, Sent, SubmitOutcome, Target};
use crate::features::chat::fields::Field;
use crate::features::groups::Naming;
use crate::shared::icons::icon;
use crate::shared::lane::Lane;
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
            .child(self.composer_menu_button(cx))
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
                        desk.chat.fields.active = None;
                        cx.notify();
                    })),
            )
            .child(self.composer_right(cx));
        div()
            .children(self.composer_menu_view(cx))
            .children(self.model_picker_view(cx))
            .children(self.slash_list(cx))
            .children(self.mention_list(cx))
            .children(self.attached_strip_view(cx))
            .child(pill)
            .into_any_element()
    }

    fn composer_menu_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("composer-menu")
            .size(px(36.))
            .flex_none()
            .flex()
            .justify_center()
            .items_center()
            .aria_label("Attachments and commands")
            .cursor_pointer()
            .child(icon("plus", 20., self.palette.foreground))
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
                color: Some(color(self.chat_ink().0)),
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
        let (back, ink) = self.chat_ink();
        let group = self.open_group().is_some();
        let working = self
            .chat
            .open
            .as_ref()
            .is_some_and(|c| c.queues() || (group && c.lane() == Lane::Needs));
        let empty = self.chat.composer.draft.is_empty();
        let circle = div()
            .size(px(36.))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(color(back))
            .text_color(color(ink));
        let go = if empty && working {
            let square = div().size(px(11.)).rounded(px(2.));
            circle
                .id("stop")
                .aria_label("Stop")
                .child(square.bg(color(ink)))
                .on_click(cx.listener(|desk, _, _, cx| desk.stop(cx)))
        } else {
            circle
                .id("send")
                .aria_label("Send")
                .when(empty, |d| d.opacity(0.45))
                .child(icon("up", 19., ink))
                .on_click(cx.listener(|desk, _, _, cx| desk.submit(cx)))
        };
        go.into_any_element()
    }

    fn draft_target(&self) -> Target {
        if self.open_group().is_some() {
            Target::Group
        } else if self.chat.open.is_some() {
            Target::Chat
        } else if self.chat.new.is_some() {
            Target::New
        } else {
            Target::Nobody
        }
    }

    fn settle_field(&mut self) {
        let clock = self.clock();
        let chat = self.chat.open.as_ref();
        let waits = |f: &Field| chat.is_some_and(|c| c.waits_on((&f.thread, f.item), clock));
        self.chat.fields.settle(clock.now_ms, waits);
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.portrait.opening.is_some() {
            return;
        }
        let to = self.draft_target();
        match self.chat.composer.draft.submit_for(to) {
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
        if self.sheet_key(event, cx) {
            return;
        }
        self.settle_field();
        if let Some(field) = self.chat.fields.active.clone() {
            return self.field_key(&field, event, cx);
        }
        if self.chat.fields.still_typing(now_ms()) {
            self.error = Some("That question is already answered.".into());
            return cx.notify();
        }
        if self.settings_key(event, cx) {
            return;
        }
        if self.search_key(event, cx) || self.naming_key(event, cx) {
            return;
        }
        if k.key != "escape" {
            self.groups.naming = Naming::default();
        }
        match k.key.as_str() {
            "enter" if k.modifiers.shift => self.chat.composer.draft.insert("\n"),
            "enter" => return self.submit(cx),
            "backspace" => self.chat.composer.draft.backspace(),
            "escape" => {
                self.close_panel();
                self.files.open = None;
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
}
