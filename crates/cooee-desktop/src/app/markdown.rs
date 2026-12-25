use cooee_ffi::models::Seated;
use gpui::{
    AnyElement, ClipboardItem, Context, FontStyle, FontWeight, HighlightStyle, InteractiveElement,
    IntoElement, ParentElement, StatefulInteractiveElement, Styled, StyledText, div, px,
};

use crate::app::Desk;
use crate::features::groups::bold;
use crate::shared::markdown::{Block, Span};
use crate::shared::style::{MONO, color, faded};

impl Desk {
    pub(crate) fn markdown(
        &self,
        key: &str,
        blocks: &[Block],
        streaming: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        let last = blocks.len().saturating_sub(1);
        let bots = self.named_bots();
        let styled = |spans: &[Span], cursor| styled(spans, cursor, p.foreground, bots);
        let views = blocks.iter().enumerate().map(|(b, block)| {
            let cursor = streaming && b == last;
            match block {
                Block::Paragraph(s) => div().child(styled(s, cursor)).into_any_element(),
                Block::Heading(s) => div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::BOLD)
                    .child(styled(s, cursor))
                    .into_any_element(),
                Block::Bullet(s) => div()
                    .flex()
                    .gap(px(8.))
                    .child("•")
                    .child(styled(s, cursor))
                    .into_any_element(),
                Block::Code { lang, text } => self.code(format!("code-{key}-{b}"), lang, text, cx),
                Block::Table(rows) => self.table(rows),
            }
        });
        div()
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
            .cursor_pointer()
            .child("Copy")
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
            }));
        let bar = div()
            .flex()
            .justify_between()
            .text_size(px(12.))
            .text_color(color(p.mute))
            .child(lang.to_owned())
            .child(copy);
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(bar)
            .child(
                div()
                    .px(px(11.))
                    .py(px(9.))
                    .rounded(px(10.))
                    .bg(color(p.background))
                    .font_family(MONO)
                    .text_size(px(12.5))
                    .child(text.to_owned()),
            )
            .into_any_element()
    }

    pub(crate) fn table(&self, rows: &[Vec<String>]) -> AnyElement {
        let p = self.palette;
        let last = rows.len().saturating_sub(1);
        let lines = rows.iter().enumerate().map(|(r, cells)| {
            let cells = cells.iter().map(|c| {
                div()
                    .flex_1()
                    .min_w_0()
                    .pr(px(8.))
                    .py(px(7.))
                    .child(c.clone())
            });
            let line = div().flex().text_size(px(14.)).children(cells);
            let line = if r == 0 {
                line.text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color(p.mute))
            } else {
                line
            };
            if r == last {
                line
            } else {
                line.border_b_1().border_color(color(p.edge))
            }
        });
        div().w_full().py(px(4.)).children(lines).into_any_element()
    }
}

fn styled(spans: &[Span], cursor: bool, fg: u32, bots: &[Seated]) -> StyledText {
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
        } else if !bots.is_empty() {
            let names = bold(&s.text, bots).into_iter();
            runs.extend(names.map(|(at, look)| (start + at.start..start + at.end, look)));
        }
    }
    if cursor {
        text.push('▍');
    }
    StyledText::new(text).with_highlights(runs)
}
