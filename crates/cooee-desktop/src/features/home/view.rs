use gpui::{
    AnyElement, AppContext, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Stateful, StatefulInteractiveElement, Styled, div, px,
};

use gpui::prelude::FluentBuilder;

use crate::app::Desk;
use crate::app::portrait::figure;
use crate::features::home::state::{Pinned, Row};
use crate::shared::style::{Tip, color, dot, floating, round};

impl Desk {
    pub(crate) fn sidebar_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let new = round("+", p)
            .id("new")
            .aria_label("New chat")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.new_chat();
                cx.notify();
            }));
        let top = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap(px(10.))
            .h(px(62.))
            .pr(px(12.))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(self.search_button(cx))
            .child(new);
        let pinned = div()
            .id("pins")
            .flex()
            .flex_none()
            .overflow_x_scroll()
            .px(px(10.))
            .gap(px(4.))
            .pt(px(10.))
            .pb(px(14.))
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
            .w(px(290.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(color(p.side))
            .border_r_1()
            .border_color(color(p.line))
            .child(top)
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
        let star = pin.chief.then(|| {
            floating(p)
                .absolute()
                .right(px(-8.))
                .bottom(px(-3.))
                .size(px(19.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.))
                .child("★")
        });
        let figure = figure(self, &format!("pin:{}", pin.id), pin.bird, 40.).children(star);
        let thread = pin.thread.clone();
        let pid = pin.id.clone();
        div()
            .id(gpui::SharedString::from(format!("pin-{}", pin.id)))
            .w(px(66.))
            .flex_none()
            .cursor_pointer()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(7.))
            .child(figure)
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_size(px(12.))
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
        let open = self.chat.open.as_ref();
        let open = open.is_some_and(|c| c.thread == row.thread);
        let line = || div().flex().items_center().gap(px(6.)).min_w_0();
        let name = line()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(row.name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(color(p.mute))
                    .child(row.time.clone()),
            );
        let last = line()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .text_color(color(p.mute))
                    .child(row.last.clone()),
            )
            .children(row.unread.then(|| dot(p.link, 9.)));
        let text = div()
            .flex_1()
            .min_w_0()
            .line_height(px(21.))
            .child(name)
            .child(last);
        let thread = row.thread.clone();
        div()
            .id(gpui::SharedString::from(format!("row-{}", row.thread)))
            .flex()
            .items_center()
            .min_w_0()
            .flex_none()
            .cursor_pointer()
            .gap(px(16.))
            .mx(px(8.))
            .rounded(px(14.))
            .pl(px(20.))
            .pr(px(12.))
            .py(px(10.))
            .when(open, |d| d.bg(color(p.card)))
            .hover(|d| d.bg(color(p.card)))
            .child(figure(self, &crate::app::jobs::row_key(row), row.bird, 28.))
            .child(text)
            .on_click(cx.listener(move |desk, _, _, cx| desk.open(thread.clone(), cx)))
            .into_any_element()
    }
}
