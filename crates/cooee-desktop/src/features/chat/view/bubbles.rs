use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Styled, div, px, relative,
};

use cooee_proto::SentFile;

use crate::app::Desk;
use crate::features::chat::state::{Mark, Row};
use crate::shared::icons::icon;
use crate::shared::markdown::{Block, bubbles};
use crate::shared::style::color;

const ROUND: f32 = 18.;
const TIGHT: f32 = 6.;

enum Part<'a> {
    Said(&'a [Block], bool, Option<&'a Mark>),
    File(&'a SentFile),
}

fn parts(row: &Row) -> Vec<Part<'_>> {
    match row {
        Row::File(file) => vec![Part::File(file)],
        Row::Agent {
            blocks,
            streaming,
            mark,
        } => {
            let count = bubbles(blocks).count();
            let said = bubbles(blocks).enumerate().map(|(n, part)| {
                let last = n + 1 == count;
                Part::Said(part, *streaming && last, mark.as_ref().filter(|_| last))
            });
            said.collect()
        }
        _ => Vec::new(),
    }
}

impl Desk {
    pub(super) fn mine(
        &self,
        text: &str,
        files: &[SentFile],
        mark: Option<&Mark>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        let bubble = (!text.is_empty()).then(|| {
            let bubble = div()
                .min_w_0()
                .max_w(relative(0.78))
                .px(px(14.))
                .py(px(10.))
                .rounded(px(ROUND))
                .bg(color(self.chat_bubble()))
                .text_color(color(p.on_bubble()))
                .child(text.to_owned());
            self.reactable(bubble, mark, true, cx)
        });
        div()
            .w_full()
            .flex()
            .flex_col()
            .flex_none()
            .items_end()
            .gap(px(3.))
            .children(bubble)
            .children(files.iter().map(|file| self.file(file)))
            .into_any_element()
    }

    pub(super) fn replies(&self, i: usize, group: &[Row], cx: &mut Context<Self>) -> AnyElement {
        let parts: Vec<Part<'_>> = group.iter().flat_map(parts).collect();
        let last = parts.len().saturating_sub(1);
        let views = parts.iter().enumerate().map(|(n, part)| {
            let (blocks, streaming, mark) = match part {
                Part::Said(blocks, streaming, mark) => (blocks, *streaming, *mark),
                Part::File(file) => return self.file(file).into_any_element(),
            };
            let body = self.markdown(&format!("{i}-{n}"), blocks, streaming, cx);
            let bubble = div()
                .min_w_0()
                .max_w_full()
                .px(px(14.))
                .py(px(10.))
                .rounded(px(ROUND))
                .when(n > 0, |d| d.rounded_tl(px(TIGHT)))
                .when(n < last, |d| d.rounded_bl(px(TIGHT)))
                .when(
                    matches!(blocks, [Block::Table(_) | Block::Code { .. }]),
                    Styled::w_full,
                )
                .bg(color(self.palette.card))
                .child(body);
            self.reactable(bubble, mark, false, cx).into_any_element()
        });
        let views: Vec<_> = views.collect();
        div()
            .w_full()
            .flex()
            .flex_col()
            .flex_none()
            .items_start()
            .gap(px(3.))
            .children(views)
            .into_any_element()
    }

    fn file(&self, file: &SentFile) -> Div {
        let p = self.palette;
        let about = file.about();
        let badge = div()
            .w(px(44.))
            .h(px(52.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(7.))
            .border_1()
            .border_color(color(p.edge))
            .bg(color(p.background))
            .text_size(px(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(color(p.mute))
            .child(file.badge());
        let words = div()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(file.title.clone()),
            )
            .children((!about.is_empty()).then(|| {
                div()
                    .text_size(px(13.))
                    .line_height(px(18.))
                    .text_color(color(p.mute))
                    .child(about)
            }));
        div()
            .w(px(340.))
            .max_w_full()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(16.))
            .bg(color(p.card))
            .child(badge)
            .child(words)
            .child(icon("right", 18., p.mute))
    }
}
