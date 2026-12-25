use super::{Desk, Visit};
use crate::app::now_ms;
use crate::features::home::state::Row;
use crate::shared::lane::ago;
use crate::shared::markdown;
use crate::shared::style::{bird, color, faded, round};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

impl Desk {
    pub(crate) fn leave_hit(&mut self, cx: &mut Context<Self>) {
        self.search.visit = None;
        self.search.revision = self.search.revision.wrapping_add(1);
        self.resume_live(cx);
        cx.notify();
    }

    pub(crate) fn history_reader(&self, v: &Visit, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let Some(row) = self.sidebar.rows.iter().find(|r| r.thread == v.hit.thread) else {
            return div().into_any_element();
        };
        let id = row.thread.clone();
        let close = div()
            .id("results-back")
            .cursor_pointer()
            .tab_stop(true)
            .p(px(12.))
            .text_color(color(p.mute))
            .child("‹  Results")
            .on_click(cx.listener(|d, _, _, cx| d.leave_hit(cx)));
        let logo = bird(self.birds.image(&format!("result:{id}")), 96., p.card);
        let header = div()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .relative()
            .child(div().absolute().top(px(8.)).left_0().child(close))
            .child(logo)
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_size(px(15.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(row.name.clone()),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(color(p.mute))
                    .child("Search result"),
            );
        let latest = round("↓", p.card, p.edge)
            .id("visit-latest")
            .aria_label("Jump to latest")
            .self_center()
            .cursor_pointer()
            .tab_stop(true)
            .flex_none()
            .size(px(44.))
            .on_click(cx.listener(move |d, _, _, cx| d.open(id.clone(), cx)));
        div()
            .min_w_0()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .px(px(18.))
            .pb(px(14.))
            .child(header)
            .child(self.context_rows(row, v, cx))
            .child(latest)
            .into_any_element()
    }

    fn context_rows(&self, row: &Row, v: &Visit, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let scroll = div()
            .id("history-slice")
            .min_h_0()
            .min_w_0()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(10.));
        if v.failed {
            let hit = v.hit.clone();
            return scroll
                .justify_center()
                .items_center()
                .child("Couldn’t open this message")
                .child(
                    div()
                        .id("retry-context")
                        .p(px(10.))
                        .cursor_pointer()
                        .child("Retry")
                        .on_click(
                            cx.listener(move |desk, _, _, cx| desk.goto_hit(hit.clone(), cx)),
                        ),
                )
                .into_any_element();
        }
        if v.lines.is_empty() {
            return scroll
                .justify_center()
                .items_center()
                .text_color(color(p.mute))
                .child("Loading messages…")
                .into_any_element();
        }
        scroll
            .overflow_y_scroll()
            .track_scroll(&v.scroll)
            .children(v.lines.iter().enumerate().map(|(i, line)| {
                self.line(
                    i,
                    line,
                    row,
                    v.highlighted.is_some() && v.hit.item == line.id,
                    cx,
                )
            }))
            .into_any_element()
    }

    fn line(
        &self,
        i: usize,
        line: &super::HistoryLine,
        row: &Row,
        highlight: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = self.palette;
        let sender = self.sender(&line.who, row);
        let own = line.who == "owner";
        let text = if own {
            div()
                .bg(color(p.card))
                .py(px(9.))
                .px(px(14.))
                .rounded(px(17.))
                .max_w_full()
                .child(line.text.clone())
                .into_any_element()
        } else {
            self.markdown(i, &markdown::parse(&line.text), false, cx)
        };
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .flex_none()
            .gap(px(4.))
            .rounded(px(14.))
            .p(px(10.))
            .when(own, Styled::items_end)
            .when(highlight, |d| d.bg(faded(p.foreground, 0.1)))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(color(p.mute))
                    .child(format!("{sender} · {}", ago(line.at, now_ms()))),
            )
            .child(text)
    }
}
