use gpui::{
    App, Context, Div, InteractiveElement, MouseButton, MouseDownEvent, ParentElement,
    ScrollHandle, SharedString, Stateful, StatefulInteractiveElement, Styled, StyledText, Window,
    canvas, div, fill, point, prelude::FluentBuilder, px, size,
};

use super::state::Part;
use super::words::Words;
use crate::app::Desk;
use crate::shared::style::color;
use crate::shared::theme::Palette;

const CARET: (f32, f32) = (2., 18.);

pub(super) struct Field<'a> {
    pub(super) id: &'static str,
    pub(super) label: &'static str,
    pub(super) hint: String,
    pub(super) words: &'a Words,
    pub(super) active: bool,
    pub(super) part: Option<Part>,
}

impl Field<'_> {
    fn click(
        &self,
        cx: &mut Context<Desk>,
        line: usize,
        at: impl Fn(&MouseDownEvent) -> usize + 'static,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        let part = self.part;
        cx.listener(move |desk, event: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            let at = at(event);
            desk.in_skills(cx, |sheet| {
                if let Some(part) = part {
                    sheet.skills.focus(part);
                }
                if let Some(words) = sheet.skills.words() {
                    words.go(line, at);
                }
            });
        })
    }

    fn line(&self, n: usize, words: &str, p: Palette, cx: &mut Context<Desk>) -> Div {
        let (line, at) = self.words.line();
        let text = StyledText::new(SharedString::from(words.to_owned()));
        let (shown, clicked) = (text.layout().clone(), text.layout().clone());
        let click = self.click(cx, n, move |event| {
            let at = clicked.index_for_position(event.position);
            at.unwrap_or_else(|near| near)
        });
        let caret = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if let Some(to) = shown.position_for_index(at) {
                    let to = to + point(px(-1.), px(1.5));
                    let bar = size(px(CARET.0), px(CARET.1));
                    window.paint_quad(fill(gpui::Bounds::new(to, bar), color(p.foreground)));
                }
            },
        );
        div()
            .relative()
            .min_h(px(21.))
            .child(text)
            .when(self.active && line == n, |d| d.child(caret.absolute()))
            .on_mouse_down(MouseButton::Left, click)
    }

    pub(super) fn view(
        &self,
        scroll: Option<&ScrollHandle>,
        p: Palette,
        cx: &mut Context<Desk>,
    ) -> Stateful<Div> {
        let end = self.click(cx, usize::MAX, |_| 0);
        let field = div()
            .id(self.id)
            .aria_label(self.label)
            .cursor_text()
            .flex_none()
            .px(px(13.))
            .py(px(10.))
            .rounded(px(12.))
            .bg(color(p.card))
            .on_mouse_down(MouseButton::Left, end);
        let field = match scroll {
            Some(scroll) => field.h(px(260.)).overflow_y_scroll().track_scroll(scroll),
            None => field,
        };
        if self.words.text().is_empty() {
            let hint = div().text_color(color(p.mute)).child(self.hint.clone());
            let caret = div().absolute().top(px(1.5)).left(px(-1.));
            let caret = caret.w(px(CARET.0)).h(px(CARET.1)).bg(color(p.foreground));
            let hint = div().relative().min_h(px(21.)).child(hint);
            return field.child(hint.when(self.active, |d| d.child(caret)));
        }
        let lines = self.words.text().split('\n').enumerate();
        let lines: Vec<Div> = lines.map(|(n, words)| self.line(n, words, p, cx)).collect();
        field.children(lines)
    }
}
