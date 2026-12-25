use gpui::{
    AnyElement, AppContext, Context, Div, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Stateful, StatefulInteractiveElement, Styled, div, px,
};

use gpui::prelude::FluentBuilder;

use crate::app::Desk;
use crate::app::portrait::figure;
use crate::features::home::state::{Pinned, Row};
use crate::shared::style::{Tip, color, dot, round};

impl Desk {
    pub(crate) fn sidebar_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let top = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap(px(10.))
            .px(px(16.))
            .py(px(12.))
            .child(
                round("+", p.card, p.edge)
                    .id("new")
                    .cursor_pointer()
                    .aria_label("New chat")
                    .on_click(cx.listener(|desk, _, _, cx| {
                        desk.new_chat();
                        cx.notify();
                    })),
            );
        let pinned = div()
            .id("pins")
            .flex()
            .flex_none()
            .overflow_x_scroll()
            .px(px(10.))
            .gap(px(6.))
            .pt(px(8.))
            .pb(px(18.))
            .children(
                self.home
                    .sidebar
                    .pinned
                    .iter()
                    .map(|pin| self.pinned(pin, cx)),
            );
        let rows = div()
            .id("rows")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(self.home_state(cx))
            .children(self.home.sidebar.rows.iter().map(|row| self.row(row, cx)));
        div()
            .w(px(284.))
            .min_w(px(211.))
            .max_w(gpui::relative(0.34))
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(color(p.line))
            .child(top.child(self.search_button(cx)))
            .children(self.search_field(cx))
            .child(self.search_body(pinned, rows, cx))
            .children(self.sidebar_update_bar(cx))
            .child(self.settings_button(cx))
            .into_any_element()
    }

    fn settings_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        div()
            .id("menu")
            .flex()
            .items_center()
            .justify_center()
            .size(px(38.))
            .ml(px(10.))
            .my(px(8.))
            .flex_none()
            .rounded_full()
            .text_color(color(p.mute))
            .text_size(px(22.))
            .cursor_pointer()
            .aria_label("Settings")
            .tooltip(move |_, cx| cx.new(|_| Tip("Settings", p)).into())
            .child("⚙︎")
            .on_click(cx.listener(|desk, _, _, cx| desk.toggle_settings(cx)))
    }

    fn home_state(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.palette;
        let view = div()
            .flex()
            .flex_col()
            .items_center()
            .text_size(px(14.))
            .text_color(color(p.mute))
            .p(px(12.));
        if self.home.problem.is_some() {
            return Some(
                view.child("Couldn’t update chats")
                    .child(
                        div()
                            .id("retry-home")
                            .cursor_pointer()
                            .p(px(10.))
                            .text_color(color(p.foreground))
                            .child("Retry")
                            .on_click(cx.listener(|desk, _, _, cx| desk.reload_home(cx))),
                    )
                    .into_any_element(),
            );
        }
        if self.home.data.is_none() {
            return Some(
                view.gap(px(10.))
                    .child(figure(
                        self,
                        "home-load",
                        crate::app::jobs::home_look(),
                        54.,
                    ))
                    .child("Loading chats…")
                    .into_any_element(),
            );
        }
        self.home
            .sidebar
            .rows
            .is_empty()
            .then(|| view.child("No chats yet").into_any_element())
    }

    fn pinned(&self, pin: &Pinned, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let badge = if pin.chief {
            Some(
                div()
                    .size(px(22.))
                    .rounded_full()
                    .bg(color(p.card))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(13.))
                    .text_color(color(p.foreground))
                    .child("★"),
            )
        } else {
            None
        };
        let figure = figure(self, &format!("pin:{}", pin.id), pin.bird, 68.)
            .children(badge.map(|b| div().absolute().right(px(-2.)).bottom(px(4.)).child(b)));
        let thread = pin.thread.clone();
        let pid = pin.id.clone();
        div()
            .id(gpui::SharedString::from(format!("pin-{}", pin.id)))
            .w(gpui::relative(0.31))
            .min_w(px(62.))
            .max_w(px(82.))
            .flex_none()
            .cursor_pointer()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .child(figure)
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(pin.name.clone()),
            )
            .on_click(cx.listener(move |desk, _, _, cx| {
                if let Some(id) = thread.clone() {
                    desk.open(id, cx);
                } else {
                    desk.new_chat_for(Some(pid.clone()));
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn row(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let open = self
            .chat
            .open
            .as_ref()
            .is_some_and(|c| c.thread == row.thread);
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(15.))
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(row.name.clone()),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(color(p.mute))
                    .truncate()
                    .child(row.last.clone()),
            );
        let side = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .text_size(px(12.))
            .flex_none()
            .text_color(color(p.mute))
            .child(row.time.clone())
            .children(row.unread.then(|| dot(p.foreground, 7.)));
        let thread = row.thread.clone();
        div()
            .id(gpui::SharedString::from(format!("row-{}", row.thread)))
            .flex()
            .items_center()
            .min_w_0()
            .flex_none()
            .cursor_pointer()
            .gap(px(9.))
            .mx(px(9.))
            .my(px(1.))
            .rounded(px(14.))
            .px(px(9.))
            .py(px(9.))
            .when(open, |d| d.bg(color(p.card)))
            .hover(|d| d.bg(color(p.line)))
            .child(figure(self, &crate::app::jobs::row_key(row), row.bird, 35.))
            .child(text)
            .child(side)
            .on_click(cx.listener(move |desk, _, _, cx| desk.open(thread.clone(), cx)))
            .into_any_element()
    }
}
