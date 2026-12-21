//! The chat pane (`chat-1440-*`): the 88 pt header bird over its name pill, the chat's title, its rows, then the
//! composer.

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use super::style::{MONO, bird, color, dot, faded};
use super::{Desk, now_ms};
use crate::model::chat::{Row, ToolStatus};

impl Desk {
    pub(super) fn chat_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let pane = div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .px(px(36.))
            .pb(px(24.));
        let Some(chat) = &self.chat else {
            let hint = if self.new_chat.is_some() {
                "A new chat"
            } else {
                "Pick a chat"
            };
            return pane
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(color(p.mute))
                        .child(hint),
                )
                .children(self.error_line())
                .child(self.composer_view(cx))
                .into_any_element();
        };
        let header = self.chat_header(&chat.name);
        let title = div()
            .text_size(px(30.))
            .font_weight(FontWeight::BOLD)
            .py(px(12.))
            .child(chat.title.clone());
        let older = chat
            .has_older()
            .then(|| self.load_older_button(chat.skipped_before(), cx));
        let rows = chat.rows(now_ms());
        let body = div()
            .id("rows")
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(6.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(older)
            .children(
                rows.iter()
                    .enumerate()
                    .map(|(i, row)| self.row_view(i, row, cx)),
            );
        pane.child(header)
            .children(self.call_bar_view(cx))
            .child(title)
            .child(body)
            .children(self.error_line())
            .child(self.composer_view(cx))
            .into_any_element()
    }

    fn load_older_button(&self, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let label = if self.loading_older {
            "Loading earlier messages…".to_owned()
        } else {
            format!("Load earlier messages ({count} older)")
        };
        div()
            .id("load-older")
            .self_center()
            .px(px(14.))
            .py(px(6.))
            .mb(px(8.))
            .rounded_full()
            .bg(color(p.card))
            .border_1()
            .border_color(color(p.edge))
            .text_size(px(13.))
            .text_color(color(p.mute))
            .child(label)
            .on_click(cx.listener(|desk, _, _, cx| desk.load_older(cx)))
            .into_any_element()
    }

    fn chat_header(&self, name: &str) -> gpui::Div {
        let p = self.palette;
        let pill = div()
            .mt(px(-14.))
            .px(px(14.))
            .py(px(4.))
            .rounded_full()
            .bg(color(p.card))
            .border_1()
            .border_color(color(p.edge))
            .font_weight(FontWeight::SEMIBOLD)
            .child(name.to_owned());
        div()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(28.))
            .child(bird(self.birds.image("header"), 88., p.card))
            .child(pill)
    }

    pub(super) fn error_line(&self) -> Option<AnyElement> {
        let p = self.palette;
        let said = self
            .error
            .clone()
            .or_else(|| self.offline.then(|| "Reconnecting…".to_owned()))?;
        Some(
            div()
                .py(px(6.))
                .text_size(px(13.))
                .text_color(color(p.amber))
                .child(said)
                .into_any_element(),
        )
    }

    fn row_view(&self, i: usize, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        match row {
            Row::You { text, files } => self.you(text, files),
            Row::Speaker { name } => div()
                .flex()
                .items_center()
                .gap(px(8.))
                .pt(px(10.))
                .child(
                    div()
                        .size(px(30.))
                        .rounded_full()
                        .bg(color(p.card))
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_weight(FontWeight::BOLD)
                        .child(name.chars().next().unwrap_or('·').to_string()),
                )
                .child(div().font_weight(FontWeight::BOLD).child(name.clone()))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(color(p.mute))
                        .child("agent"),
                )
                .into_any_element(),
            Row::Agent { blocks, streaming } => self.markdown(i, blocks, *streaming, cx),
            Row::Tool {
                verb,
                subject,
                status,
            } => self.tool(verb, subject, *status),
            Row::Card { thread, card } => self.card(i, thread, card, cx),
            Row::Note(text) => div()
                .text_size(px(13.))
                .text_color(color(p.mute))
                .child(text.clone())
                .into_any_element(),
            Row::Working { time } => self.working(time, cx),
            Row::Queued { text, random_id } => self.queued(text, random_id, cx),
            Row::Unsent { text } => self.you(text, &[]).into_any_element(),
        }
    }

    fn you(&self, text: &str, files: &[String]) -> AnyElement {
        let p = self.palette;
        let files = files.iter().map(|f| {
            div()
                .flex()
                .gap(px(10.))
                .pt(px(8.))
                .child(div().text_color(color(p.link)).child("▤"))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(f.clone()))
        });
        div()
            .flex()
            .justify_end()
            .pl(px(220.))
            .child(
                div()
                    .flex_1()
                    .max_w(px(900.))
                    .px(px(14.))
                    .py(px(12.))
                    .rounded(px(18.))
                    .bg(color(p.card))
                    .child(text.to_owned())
                    .children(files),
            )
            .into_any_element()
    }

    fn tool(&self, verb: &str, subject: &str, status: ToolStatus) -> AnyElement {
        let p = self.palette;
        let (mark, tone) = match status {
            ToolStatus::Done => ("✓", p.foreground),
            ToolStatus::Running => ("↻", p.green),
            ToolStatus::Failed => ("✕", p.red),
        };
        div()
            .ml(px(40.))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(14.))
            .py(px(12.))
            .border_1()
            .border_color(color(p.edge))
            .bg(faded(p.card, 0.6))
            .child(div().text_color(color(tone)).child(mark))
            .child(
                div()
                    .font_family(MONO)
                    .font_weight(FontWeight::BOLD)
                    .child(verb.to_owned()),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(color(p.mute))
                    .truncate()
                    .child(subject.to_owned()),
            )
            .into_any_element()
    }

    fn working(&self, time: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let stop = div()
            .id("stop")
            .text_color(color(p.red))
            .child("stop")
            .on_click(cx.listener(|desk, _, _, cx| desk.stop(cx)));
        div()
            .flex()
            .justify_between()
            .pt(px(14.))
            .text_size(px(14.))
            .text_color(color(p.mute))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(dot(p.foreground, 7.))
                    .child(format!("working {time}")),
            )
            .child(stop)
            .into_any_element()
    }

    fn queued(&self, text: &str, random_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let (now_id, gone_id) = (random_id.to_owned(), random_id.to_owned());
        let edit_text = text.to_owned();
        let edit_id = random_id.to_owned();
        let actions = div()
            .flex()
            .gap(px(12.))
            .child(
                div()
                    .id(gpui::SharedString::from(format!("now-{random_id}")))
                    .font_weight(FontWeight::MEDIUM)
                    .child("send now")
                    .on_click(
                        cx.listener(move |desk, _, _, cx| desk.requeue(now_id.clone(), true, cx)),
                    ),
            )
            .child(
                div()
                    .id(gpui::SharedString::from(format!("edit-{random_id}")))
                    .text_color(color(p.mute))
                    .child("edit")
                    .on_click(cx.listener(move |desk, _, _, cx| {
                        desk.composer.insert(&edit_text);
                        desk.requeue(edit_id.clone(), false, cx);
                    })),
            )
            .child(
                div()
                    .id(gpui::SharedString::from(format!("rm-{random_id}")))
                    .text_color(color(p.red))
                    .child("remove")
                    .on_click(
                        cx.listener(move |desk, _, _, cx| desk.requeue(gone_id.clone(), false, cx)),
                    ),
            );
        div()
            .flex()
            .justify_between()
            .text_size(px(14.))
            .text_color(color(p.mute))
            .child(text.to_owned())
            .child(actions)
            .into_any_element()
    }
}
