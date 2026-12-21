//! The agent's markdown in the chat (`chat-1440-*`): paragraphs with bold, italic and code runs, code blocks with
//! their copy button, and tables.

use gpui::{
    AnyElement, ClipboardItem, Context, FontStyle, FontWeight, HighlightStyle, InteractiveElement,
    IntoElement, ParentElement, StatefulInteractiveElement, Styled, StyledText, div, px,
};

use super::Desk;
use super::style::{MONO, color, faded};
use crate::model::markdown::{Block, Span};

impl Desk {
    pub(super) fn markdown(
        &self,
        i: usize,
        blocks: &[Block],
        streaming: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        let last = blocks.len().saturating_sub(1);
        let views = blocks.iter().enumerate().map(|(b, block)| {
            let cursor = streaming && b == last;
            match block {
                Block::Paragraph(s) => div()
                    .child(styled(s, cursor, p.foreground))
                    .into_any_element(),
                Block::Heading(s) => div()
                    .text_size(px(19.))
                    .font_weight(FontWeight::BOLD)
                    .child(styled(s, cursor, p.foreground))
                    .into_any_element(),
                Block::Bullet(s) => div()
                    .flex()
                    .gap(px(8.))
                    .child("•")
                    .child(styled(s, cursor, p.foreground))
                    .into_any_element(),
                Block::Code { lang, text } => self.code(format!("code-{i}-{b}"), lang, text, cx),
                Block::Table(rows) => self.table(rows),
            }
        });
        div()
            .ml(px(40.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(views)
            .into_any_element()
    }

    fn code(&self, id: String, lang: &str, text: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let copied = text.to_owned();
        let copy = div()
            .id(gpui::SharedString::from(id))
            .text_color(color(p.mute))
            .child("Copy")
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
            }));
        let bar = div()
            .flex()
            .justify_end()
            .gap(px(16.))
            .px(px(14.))
            .py(px(10.))
            .text_size(px(13.))
            .border_b_1()
            .border_color(color(p.edge))
            .child(div().text_color(color(p.mute)).child(lang.to_owned()))
            .child(copy);
        div()
            .rounded(px(10.))
            .border_1()
            .border_color(color(p.edge))
            .bg(color(p.card))
            .child(bar)
            .child(
                div()
                    .px(px(14.))
                    .py(px(12.))
                    .font_family(MONO)
                    .text_size(px(14.))
                    .child(text.to_owned()),
            )
            .into_any_element()
    }

    pub(super) fn table(&self, rows: &[Vec<String>]) -> AnyElement {
        let p = self.palette;
        let lines = rows.iter().enumerate().map(|(r, cells)| {
            let weight = if r == 0 {
                FontWeight::BOLD
            } else {
                FontWeight::NORMAL
            };
            div()
                .flex()
                .border_b_1()
                .border_color(color(p.edge))
                .font_weight(weight)
                .children(
                    cells
                        .iter()
                        .map(|c| div().flex_1().px(px(10.)).py(px(6.)).child(c.clone())),
                )
        });
        div()
            .border_1()
            .border_color(color(p.edge))
            .rounded(px(8.))
            .children(lines)
            .into_any_element()
    }
}

/// A paragraph's spans as one text: bold, italic and code runs, with the streaming cursor at its end.
fn styled(spans: &[Span], cursor: bool, fg: u32) -> StyledText {
    let mut text = String::new();
    let mut runs = Vec::new();
    for s in spans {
        let start = text.len();
        text.push_str(&s.text);
        let style = HighlightStyle {
            font_weight: s.bold.then_some(FontWeight::BOLD),
            font_style: s.italic.then_some(FontStyle::Italic),
            background_color: s.code.then(|| faded(fg, 0.12)),
            ..HighlightStyle::default()
        };
        if style != HighlightStyle::default() {
            runs.push((start..text.len(), style));
        }
    }
    if cursor {
        text.push('▍');
    }
    StyledText::new(text).with_highlights(runs)
}
