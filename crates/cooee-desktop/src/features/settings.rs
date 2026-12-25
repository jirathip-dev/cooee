use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, StatefulInteractiveElement, Styled, div, px,
};

use crate::app::Desk;
use crate::shared::icons::icon;
use crate::shared::style::{color, round};

#[derive(Debug, Default)]
pub struct SettingsState {
    pub open: bool,
    page: Page,
}

/// A page of Settings, in the order the sidebar lists them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    SignIns,
    Connectors,
    Devices,
    Look,
}

const PAGES: [(Page, &str, &str); 4] = [
    (Page::SignIns, "key", "Sign-ins"),
    (Page::Connectors, "plug", "Connectors"),
    (Page::Devices, "phone", "Devices"),
    (Page::Look, "spark", "Look and sound"),
];

impl Desk {
    pub(crate) fn toggle_settings(&mut self, cx: &mut Context<Self>) {
        if self.settings.open {
            self.settings.open = false;
        } else {
            self.show_settings(self.settings.page, cx);
        }
        cx.notify();
    }

    pub(crate) fn show_settings(&mut self, page: Page, cx: &mut Context<Self>) {
        self.dismiss_search(cx);
        self.error = None;
        self.settings = SettingsState { open: true, page };
        match page {
            Page::SignIns => self.load_signins(cx),
            Page::Connectors => self.load_connectors(cx),
            Page::Devices => self.load_devices(cx),
            Page::Look => {}
        }
        cx.notify();
    }

    fn settings_page(&self, cx: &mut Context<Self>) -> Div {
        match self.settings.page {
            Page::SignIns => self.signins_page(cx),
            Page::Connectors => self.connectors_page(cx),
            Page::Devices => self.devices_page(cx),
            Page::Look => self.look_page(cx),
        }
    }

    pub(crate) fn settings_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if !self.settings.open || event.keystroke.modifiers.platform {
            return false;
        }
        if event.keystroke.key == "escape" {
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
        let pages = PAGES.map(|(page, glyph, name)| {
            let on = page == self.settings.page;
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
        let page = PAGES.iter().find(|(page, ..)| *page == self.settings.page);
        let name = page.map_or("", |(_, _, name)| *name);
        let title = div()
            .text_size(px(22.))
            .line_height(px(31.))
            .font_weight(FontWeight::BOLD)
            .child(name);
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
            .child(self.settings_page(cx))
            .into_any_element()
    }
}
