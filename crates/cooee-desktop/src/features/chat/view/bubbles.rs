use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Styled, div, px, relative,
};

use crate::app::Desk;
use crate::features::chat::state::Row;
use crate::shared::markdown::{Block, bubbles};
use crate::shared::style::color;

const ROUND: f32 = 18.;
const TIGHT: f32 = 6.;

impl Desk {
    pub(super) fn mine(&self, text: &str, files: &[String]) -> AnyElement {
        let p = self.palette;
        let bubble = (!text.is_empty()).then(|| {
            div()
                .min_w_0()
                .max_w(relative(0.78))
                .px(px(14.))
                .py(px(10.))
                .rounded(px(ROUND))
                .bg(color(self.chat_bubble()))
                .text_color(color(p.on_bubble()))
                .child(text.to_owned())
        });
        div()
            .w_full()
            .flex()
            .flex_col()
            .flex_none()
            .items_end()
            .gap(px(3.))
            .children(bubble)
            .children(files.iter().map(|name| self.file(name)))
            .into_any_element()
    }

    pub(super) fn replies(&self, i: usize, group: &[Row], cx: &mut Context<Self>) -> AnyElement {
        let parts: Vec<(&[Block], bool)> = group
            .iter()
            .filter_map(|row| match row {
                Row::Agent { blocks, streaming } => Some((blocks, *streaming)),
                _ => None,
            })
            .flat_map(|(blocks, streaming)| {
                let count = bubbles(blocks).count();
                bubbles(blocks)
                    .enumerate()
                    .map(move |(n, part)| (part, streaming && n + 1 == count))
            })
            .collect();
        let last = parts.len().saturating_sub(1);
        let views = parts.iter().enumerate().map(|(n, (part, streaming))| {
            let body = self.markdown(&format!("{i}-{n}"), part, *streaming, cx);
            div()
                .min_w_0()
                .max_w_full()
                .px(px(14.))
                .py(px(10.))
                .rounded(px(ROUND))
                .when(n > 0, |d| d.rounded_tl(px(TIGHT)))
                .when(n < last, |d| d.rounded_bl(px(TIGHT)))
                .when(
                    matches!(part, [Block::Table(_) | Block::Code { .. }]),
                    Styled::w_full,
                )
                .bg(color(self.palette.card))
                .child(body)
        });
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

    fn file(&self, name: &str) -> Div {
        let p = self.palette;
        let kind = name
            .rsplit_once('.')
            .map_or_else(|| "FILE".to_owned(), |(_, ext)| ext.to_uppercase());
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
            .child(
                div()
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
                    .child(kind),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name.to_owned()),
            )
    }
}
