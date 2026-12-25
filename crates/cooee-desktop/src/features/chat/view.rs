mod bubbles;
pub(crate) mod found;
mod header;
mod latest;
pub(super) mod reactions;
mod steps;

use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    Stateful, StatefulInteractiveElement, Styled, div, px, relative,
};

use crate::app::Desk;
use crate::features::chat::pane::Reload;
use crate::features::chat::state::{Chat, Row};
use crate::shared::card::link;
use crate::shared::style::{color, floating};

fn column() -> Div {
    div()
        .w_full()
        .min_w_0()
        .max_w(px(668.))
        .mx_auto()
        .px(px(24.))
}

impl Desk {
    pub(crate) fn chat_view(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(state) = &self.portrait.opening {
            return self.opening_view(state, cx);
        }
        let pane = div()
            .relative()
            .min_w_0()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .text_size(px(15.))
            .line_height(px(21.));
        let foot = column()
            .flex_none()
            .pb(px(18.))
            .children(self.status_line(cx))
            .children(self.error_line())
            .children(self.reload_line(cx))
            .child(self.composer_view(cx));
        let Some(chat) = &self.chat.open else {
            return pane
                .child(self.no_chat_hint())
                .child(foot)
                .into_any_element();
        };
        let body = self.conversation(chat, cx);
        pane.child(self.with_latest_arrow(body, cx))
            .child(foot)
            .child(self.chat_header(&chat.thread, (&chat.name, chat.bird), cx))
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
        let rows = chat.rows(self.clock());
        let hello = rows.is_empty() && self.open_group().is_some();
        let hello = hello.then(|| {
            self.quiet("Say hello to everyone.")
                .self_center()
                .into_any_element()
        });
        let older = older.or(hello);
        self.said(&rows, &self.chat.scroll, older, cx)
    }

    pub(crate) fn said(
        &self,
        rows: &[Row],
        scroll: &ScrollHandle,
        older: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let groups = rows
            .chunk_by(|a, b| {
                let said = |r: &Row| matches!(r, Row::Agent { .. } | Row::File(_));
                (said(a) && said(b)) || matches!((a, b), (Row::Tool { .. }, Row::Tool { .. }))
            })
            .enumerate()
            .filter_map(|(i, group)| self.chat_group(i, group, cx));
        div()
            .id("conversation")
            .min_h_0()
            .min_w_0()
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .child(
                column()
                    .min_h(relative(1.))
                    .flex()
                    .flex_col()
                    .justify_end()
                    .gap(px(14.))
                    .pt(px(76.))
                    .pb(px(14.))
                    .children(older)
                    .children(groups),
            )
    }

    fn chat_group(&self, i: usize, group: &[Row], cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = group.last()?;
        Some(match row {
            Row::Speaker { .. } if self.named_bots().is_empty() => return None,
            Row::Speaker { bot } => self.speaker(bot),
            Row::Day(day) => self
                .quiet(day)
                .self_center()
                .text_size(px(12.))
                .into_any_element(),
            Row::Note(text) => self.quiet(text).into_any_element(),
            Row::You { text, files, mark } => self.mine(text, files, Some(mark), cx),
            Row::Unsent { text } => self.mine(text, &[], None, cx),
            Row::Agent { .. } | Row::File(_) => self.replies(i, group, cx),
            Row::Tool { .. } => self.steps(i, group, cx),
            Row::Card { thread, item, card } => self.card(thread, *item, card, cx),
            Row::Folded(line) => self.folded(line),
            Row::Failed(failure) => self.failed(failure, cx),
            Row::Queued { text, random_id } => self.queued(text, random_id, cx),
        })
    }

    fn quiet(&self, text: &str) -> Div {
        div()
            .text_size(px(13.5))
            .text_color(color(self.palette.mute))
            .child(text.to_owned())
    }

    fn load_older_button(&self, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let label = if self.chat.loading_older {
            "Loading earlier messages…".to_owned()
        } else {
            format!("Load earlier messages ({count} older)")
        };
        floating(self.palette)
            .id("load-older")
            .self_center()
            .cursor_pointer()
            .px(px(14.))
            .py(px(6.))
            .rounded_full()
            .text_size(px(13.))
            .child(label)
            .on_click(cx.listener(|desk, _, _, cx| desk.load_older(cx)))
            .into_any_element()
    }

    fn reload_line(&self, cx: &mut Context<Self>) -> Option<Div> {
        let Reload::Failed(problem) = &self.chat.reload else {
            return None;
        };
        let again = link("reload-chat", "Try again", self.palette)
            .flex_none()
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.reload_chat(cx);
                cx.notify();
            }));
        let said = div().min_w_0().text_color(color(self.palette.red));
        let said = said.child(format!("New messages aren’t showing. {problem}"));
        Some(
            div()
                .flex()
                .gap(px(10.))
                .pb(px(10.))
                .text_size(px(13.))
                .child(said)
                .child(again),
        )
    }

    pub(crate) fn error_line(&self) -> Option<AnyElement> {
        let p = self.palette;
        let (said, tone) = match &self.error {
            Some(error) => (error.clone(), p.red),
            None if self.offline => ("Reconnecting…".to_owned(), p.mute),
            None => return None,
        };
        Some(
            div()
                .pb(px(10.))
                .text_size(px(13.))
                .text_color(color(tone))
                .child(said)
                .into_any_element(),
        )
    }
}
