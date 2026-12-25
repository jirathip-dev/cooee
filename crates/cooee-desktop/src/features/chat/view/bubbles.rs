use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px, relative,
};

use cooee_proto::SentFile;

use crate::app::Desk;
use crate::features::chat::state::{Mark, Row};
use crate::features::chat::view::found::Found;
use crate::shared::icons::icon;
use crate::shared::markdown::{Block, bubbles};
use crate::shared::style::color;

const ROUND: f32 = 18.;
const TIGHT: f32 = 6.;

enum Part<'a> {
    Said {
        blocks: &'a [Block],
        streaming: bool,
        mark: Option<&'a Mark>,
        found: bool,
    },
    File(&'a SentFile),
}

fn parts<'a>(row: &'a Row, found: Option<&Found>) -> Vec<Part<'a>> {
    match row {
        Row::File(file) => vec![Part::File(file)],
        Row::Agent {
            blocks,
            streaming,
            mark,
        } => {
            let count = bubbles(blocks).count();
            let found = found
                .filter(|f| mark.as_ref().is_some_and(|m| m.item == f.item))
                .map(|f| f.part(bubbles(blocks)));
            let said = bubbles(blocks).enumerate().map(|(n, blocks)| {
                let last = n + 1 == count;
                Part::Said {
                    blocks,
                    streaming: *streaming && last,
                    mark: mark.as_ref().filter(|_| last),
                    found: found == Some(n),
                }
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
                .child(self.named(text));
            let found = self
                .found()
                .filter(|f| mark.is_some_and(|m| m.item == f.item));
            let bubble = match found {
                Some(found) => found.ring(bubble, p.lead),
                None => bubble,
            };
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
            .children(
                files
                    .iter()
                    .enumerate()
                    .map(|(n, file)| self.file(&format!("own-{n}"), file, cx)),
            )
            .into_any_element()
    }

    pub(super) fn replies(&self, i: usize, group: &[Row], cx: &mut Context<Self>) -> AnyElement {
        let parts: Vec<Part<'_>> = group.iter().flat_map(|r| parts(r, self.found())).collect();
        let last = parts.len().saturating_sub(1);
        let views = parts.iter().enumerate().map(|(n, part)| {
            let (blocks, streaming, mark, found) = match part {
                Part::Said {
                    blocks,
                    streaming,
                    mark,
                    found,
                } => (blocks, *streaming, *mark, *found),
                Part::File(file) => {
                    return self.file(&format!("{i}-{n}"), file, cx);
                }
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
            let bubble = match self.found().filter(|_| found) {
                Some(found) => found.ring(bubble, self.palette.lead),
                None => bubble,
            };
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

    fn file(&self, id: &str, file: &SentFile, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let about = if self.files.shows(file) {
            "Open now".to_owned()
        } else {
            file.about()
        };
        let opens = file.clone();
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
            .id(format!("file-{id}-{}", file.name))
            .cursor_pointer()
            .aria_label(format!("Open {}", file.title))
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.open_file(opens.clone(), cx);
                cx.notify();
            }))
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
            .into_any_element()
    }
}
