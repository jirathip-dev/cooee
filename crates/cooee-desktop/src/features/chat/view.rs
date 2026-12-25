mod latest;

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::app::{Desk, now_ms};
use crate::features::chat::state::{Chat, Row, ToolStatus};
use crate::shared::style::{color, faded};

fn is_tool(row: &Row) -> bool {
    matches!(row, Row::Tool { .. })
}

impl Desk {
    pub(crate) fn chat_view(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(state) = &self.portrait.opening {
            return self.opening_view(state, cx);
        }
        let pane = div()
            .min_w_0()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .px(px(20.))
            .pb(px(16.));
        let Some(chat) = &self.chat.open else {
            return pane
                .child(self.no_chat_hint())
                .children(self.error_line())
                .child(self.composer_view(cx))
                .into_any_element();
        };
        let header = self.chat_header(&chat.name, chat.bird, cx);
        let body = self.conversation(chat, cx);
        pane.child(header)
            .children(self.call_bar_view(cx))
            .child(self.with_latest_arrow(body, cx))
            .children(self.status_line(cx))
            .children(self.error_line())
            .child(self.composer_view(cx))
            .into_any_element()
    }

    fn no_chat_hint(&self) -> Div {
        let hint = if self.chat.new.is_some() {
            "A new chat"
        } else {
            "Pick a chat"
        };
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_color(color(self.palette.mute))
            .child(hint)
    }

    fn conversation(&self, chat: &Chat, cx: &mut Context<Self>) -> Stateful<Div> {
        let older = chat
            .has_older()
            .then(|| self.load_older_button(chat.skipped_before(), cx));
        let rows = chat.rows(now_ms());
        div()
            .id("conversation")
            .min_h_0()
            .min_w_0()
            .on_scroll(cx.listener(|desk, _, _, cx| {
                desk.portrait.reading();
                cx.notify();
            }))
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(6.))
            .overflow_y_scroll()
            .track_scroll(&self.chat.scroll)
            .children(older)
            .children(
                rows.chunk_by(|a, b| is_tool(a) && is_tool(b))
                    .enumerate()
                    .filter_map(|(i, group)| self.chat_group(&chat.name, i, group, cx)),
            )
    }

    fn chat_group(
        &self,
        name: &str,
        i: usize,
        group: &[Row],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let last = group.last()?;
        match last {
            Row::Working { .. } => None,
            Row::Speaker { name: speaker } if speaker == name => None,
            Row::Tool { .. } if group.len() > 1 => Some(self.tool_group(i, group, cx)),
            _ => Some(self.row_view(i, last, cx)),
        }
    }

    fn load_older_button(&self, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let label = if self.chat.loading_older {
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

    pub(crate) fn error_line(&self) -> Option<AnyElement> {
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
                .pt(px(10.))
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color(p.mute))
                .child(name.clone())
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
            Row::Working { .. } => div().into_any_element(),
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
            .pl(px(44.))
            .min_w_0()
            .child(
                div()
                    .min_w_0()
                    .max_w_full()
                    .px(px(14.))
                    .py(px(12.))
                    .rounded(px(18.))
                    .bg(faded(self.chat_accent(), if p.dark { 0.24 } else { 0.14 }))
                    .child(text.to_owned())
                    .children(files),
            )
            .into_any_element()
    }

    fn tool_group(&self, i: usize, group: &[Row], cx: &mut Context<Self>) -> AnyElement {
        let open = self.portrait.tools == Some(i);
        let failed = group.iter().any(|r| {
            matches!(
                r,
                Row::Tool {
                    status: ToolStatus::Failed,
                    ..
                }
            )
        });
        let title = format!(
            "{} steps{}",
            group.len(),
            if failed { " · Failed" } else { "" }
        );
        let trigger = div()
            .id(("steps", i))
            .tab_stop(true)
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(6.))
            .py(px(6.))
            .self_start()
            .text_size(px(14.))
            .text_color(color(if failed {
                self.palette.red
            } else {
                self.palette.mute
            }))
            .aria_label(format!(
                "{} {title}",
                if open { "Collapse" } else { "Expand" }
            ))
            .child(if open { "⌄" } else { "›" })
            .child(title)
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.portrait.tools = (!open).then_some(i);
                cx.notify();
            }));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .min_w_0()
            .child(trigger)
            .children(
                group
                    .iter()
                    .filter(|_| open)
                    .map(|r| self.row_view(i, r, cx)),
            )
            .into_any_element()
    }

    fn tool(&self, verb: &str, subject: &str, status: ToolStatus) -> AnyElement {
        let p = self.palette;
        let (mark, tone) = match status {
            ToolStatus::Done => ("✓", p.mute),
            ToolStatus::Running => ("↻", p.foreground),
            ToolStatus::Failed => ("✕", p.red),
        };
        div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(9.))
            .py(px(5.))
            .text_size(px(14.))
            .child(div().text_color(color(tone)).child(mark))
            .child(div().font_weight(FontWeight::MEDIUM).child(verb.to_owned()))
            .child(
                div()
                    .min_w_0()
                    .text_color(color(p.mute))
                    .truncate()
                    .child(subject.to_owned()),
            )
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
                        desk.chat.composer.draft.insert(&edit_text);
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
            .min_w_0()
            .gap(px(8.))
            .child(div().min_w_0().flex_1().truncate().child(text.to_owned()))
            .child(actions.flex_none())
            .into_any_element()
    }
}
