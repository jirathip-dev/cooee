use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, StatefulInteractiveElement, Styled, div, px,
};

use crate::app::Desk;
use crate::features;
use crate::shared::icons::icon;
use crate::shared::style::{color, round};

pub(crate) struct Page {
    pub(crate) name: &'static str,
    pub(crate) glyph: &'static str,
    pub(crate) load: fn(&Desk, &mut Context<Desk>),
    pub(crate) view: fn(&Desk, &mut Context<Desk>) -> Div,
}

static PAGES: &[&Page] = &[
    &features::signins::PAGE,
    &features::connectors::PAGE,
    &features::notifications::PAGE,
    &features::devices::PAGE,
    &features::look::PAGE,
];

pub(crate) struct SettingsState {
    pub(crate) open: bool,
    page: &'static Page,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            open: false,
            page: &features::signins::PAGE,
        }
    }
}

impl Desk {
    pub(crate) fn toggle_settings(&mut self, cx: &mut Context<Self>) {
        if self.settings.open {
            self.settings.open = false;
            self.chat.fields.active = None;
        } else {
            self.show_settings(self.settings.page, cx);
        }
        cx.notify();
    }

    pub(crate) fn show_settings(&mut self, page: &'static Page, cx: &mut Context<Self>) {
        self.dismiss_search(cx);
        self.chat.close_menus();
        self.chat.fields.active = None;
        self.error = None;
        self.settings = SettingsState { open: true, page };
        (page.load)(self, cx);
        cx.notify();
    }

    pub(crate) fn settings_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let k = &event.keystroke;
        let search = k.modifiers.platform && matches!(k.key.as_str(), "k" | "f");
        if !self.settings.open || search {
            return false;
        }
        if k.key == "escape" {
            self.toggle_settings(cx);
        }
        true
    }

    pub(crate) fn settings_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let back = round(icon("back", 18., p.foreground), p)
            .id("settings-back")
            .aria_label("Back to chats")
            .on_click(cx.listener(|desk, _, _, cx| desk.toggle_settings(cx)));
        let top = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .h(px(62.))
            .pr(px(12.))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(back);
        let pages = PAGES.iter().map(|&page| {
            let (name, glyph) = (page.name, page.glyph);
            let on = std::ptr::eq(page, self.settings.page);
            div()
                .id(name)
                .flex()
                .items_center()
                .gap(px(11.))
                .h(px(41.))
                .px(px(13.))
                .rounded(px(11.))
                .cursor_pointer()
                .when(on, |d| {
                    d.bg(color(p.card)).font_weight(FontWeight::SEMIBOLD)
                })
                .hover(|d| d.bg(color(p.card)))
                .child(icon(glyph, 18., p.foreground))
                .child(name)
                .on_click(cx.listener(move |desk, _, _, cx| desk.show_settings(page, cx)))
        });
        div()
            .w(px(230.))
            .flex_none()
            .h_full()
            .bg(color(p.side))
            .border_r_1()
            .border_color(color(p.line))
            .text_size(px(15.))
            .child(top)
            .child(div().px(px(10.)).children(pages))
            .into_any_element()
    }

    pub(crate) fn settings_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let page = self.settings.page;
        let title = div()
            .text_size(px(22.))
            .line_height(px(31.))
            .font_weight(FontWeight::BOLD)
            .child(page.name);
        div()
            .id("settings-page")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(9.))
            .px(px(40.))
            .py(px(26.))
            .overflow_y_scroll()
            .text_size(px(15.))
            .line_height(px(21.))
            .child(title)
            .children(self.error_line())
            .child((page.view)(self, cx))
            .into_any_element()
    }
}
