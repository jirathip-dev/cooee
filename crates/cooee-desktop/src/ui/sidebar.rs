//! The sessions sidebar (`sessions-1440-*`): ⚙ left and + right, the pinned birds (76 pt, Chief's star, a dot
//! while one has unread chats), then a row per chat: its bird, its name, its last line toned by state, its time,
//! one unread dot and a chevron.

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use gpui::prelude::FluentBuilder;

use super::Desk;
use super::style::{bird, color, dot, round};
use crate::model::lane::Lane;
use crate::model::sidebar::{Pinned, Row};

/// The sidebar's width (the design's 400 pt column at 1440).
const WIDTH: f32 = 400.;

impl Desk {
    pub(super) fn sidebar_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let top =
            div()
                .flex()
                .justify_between()
                .px(px(18.))
                .pt(px(40.))
                .child(
                    round("⚙", p.card, p.edge)
                        .id("menu")
                        .on_click(cx.listener(|desk, _, _, cx| desk.toggle_settings(cx))),
                )
                .child(round("+", p.card, p.edge).id("new").on_click(cx.listener(
                    |desk, _, _, cx| {
                        desk.new_chat();
                        cx.notify();
                    },
                )));
        let pinned = div()
            .flex()
            .justify_around()
            .px(px(8.))
            .pt(px(24.))
            .pb(px(16.))
            .children(self.sidebar.pinned.iter().map(|pin| self.pinned(pin, cx)));
        let rows = div()
            .id("rows")
            .flex()
            .flex_col()
            .flex_1()
            .overflow_y_scroll()
            .children(self.sidebar.rows.iter().map(|row| self.row(row, cx)));
        div()
            .w(px(WIDTH))
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(color(p.line))
            .child(top)
            .child(pinned)
            .child(rows)
            .children(self.sidebar_update_bar(cx))
            .into_any_element()
    }

    fn pinned(&self, pin: &Pinned, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let badge = if pin.chief {
            Some(
                div()
                    .size(px(22.))
                    .rounded_full()
                    .bg(color(p.amber))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(13.))
                    .text_color(color(0xff_ffff))
                    .child("★"),
            )
        } else if pin.unread {
            Some(dot(
                if pin.lane == Lane::Needs {
                    p.red
                } else {
                    p.amber
                },
                10.,
            ))
        } else {
            None
        };
        let figure = div()
            .relative()
            .child(bird(
                self.birds.image(&format!("pin:{}", pin.id)),
                76.,
                p.card,
            ))
            .children(badge.map(|b| div().absolute().right(px(-2.)).bottom(px(4.)).child(b)));
        let thread = pin.thread.clone();
        let pid = pin.id.clone();
        div()
            .id(gpui::SharedString::from(format!("pin-{}", pin.id)))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .child(figure)
            .child(
                div()
                    .text_size(px(15.))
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
        let open = self.chat.as_ref().is_some_and(|c| c.thread == row.thread);
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(row.name.clone()),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(color(p.tone(row.lane)))
                    .truncate()
                    .child(row.last.clone()),
            );
        let side = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .text_size(px(14.))
            .text_color(color(p.mute))
            .child(row.time.clone())
            .children(row.unread.then(|| dot(p.foreground, 8.)))
            .child("›");
        let thread = row.thread.clone();
        div()
            .id(gpui::SharedString::from(format!("row-{}", row.thread)))
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(22.))
            .py(px(12.))
            .when(open, |d| d.bg(color(p.card)))
            .hover(|d| d.bg(color(p.line)))
            .child(bird(
                self.birds.image(&format!("row:{}", row.thread)),
                40.,
                p.card,
            ))
            .child(text)
            .child(side)
            .on_click(cx.listener(move |desk, _, _, cx| desk.open(thread.clone(), cx)))
            .into_any_element()
    }
}
