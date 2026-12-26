use gpui::prelude::FluentBuilder;
use gpui::{
    BoxShadow, Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, Stateful, Styled, div, px,
};

use crate::shared::icons::icon;
use crate::shared::style::{button, color, faded};
use crate::shared::theme::Palette;

#[must_use]
pub(crate) fn head(label: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .justify_between()
        .px(px(4.))
        .pt(px(8.))
        .text_size(px(13.))
        .line_height(px(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(div().text_color(color(p.mute)).child(label.into()))
}

#[must_use]
pub(crate) fn link(id: impl Into<ElementId>, label: &'static str, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .text_color(color(p.link))
        .child(label)
}

#[must_use]
pub(crate) fn quiet(text: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .px(px(4.))
        .text_size(px(13.))
        .line_height(px(18.))
        .text_color(color(p.mute))
        .child(text.into())
}

#[must_use]
pub(crate) fn boxed(lines: impl IntoIterator<Item = Div>, p: Palette) -> Div {
    let lines = lines.into_iter().enumerate();
    div()
        .flex_none()
        .rounded(px(16.))
        .bg(color(p.card))
        .children(
            lines.map(|(i, line)| line.when(i > 0, |d| d.border_t_1().border_color(color(p.edge)))),
        )
}

#[must_use]
pub(crate) fn line(
    glyph: Option<&'static str>,
    title: impl Into<SharedString>,
    about: impl Into<SharedString>,
    p: Palette,
) -> Div {
    let about = about.into();
    let about = (!about.is_empty()).then(|| {
        div()
            .truncate()
            .text_size(px(13.))
            .line_height(px(18.))
            .text_color(color(p.mute))
            .child(about)
    });
    let title = div()
        .truncate()
        .font_weight(FontWeight::MEDIUM)
        .child(title.into());
    div()
        .flex()
        .items_center()
        .gap(px(11.))
        .px(px(13.))
        .py(px(10.))
        .min_h(px(48.))
        .children(glyph.map(|name| icon(name, 18., p.foreground)))
        .child(div().flex_1().min_w_0().child(title).children(about))
}

#[must_use]
pub(crate) fn small(label: impl Into<SharedString>, strong: bool, p: Palette) -> Div {
    button(label, strong, p)
        .h(px(30.))
        .px(px(13.))
        .text_size(px(13.))
}

#[must_use]
pub(crate) fn segments(choices: impl IntoIterator<Item = Stateful<Div>>, p: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .p(px(2.))
        .rounded(px(10.))
        .bg(color(p.raised))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .children(choices)
}

#[must_use]
pub(crate) fn segment(label: &'static str, on: bool, p: Palette) -> Stateful<Div> {
    let shadow = BoxShadow::new(px(0.), px(1.), faded(0, 0.15)).blur_radius(px(3.));
    div()
        .id(label)
        .cursor_pointer()
        .px(px(12.))
        .py(px(5.))
        .rounded(px(8.))
        .text_color(color(if on { p.foreground } else { p.mute }))
        .when(on, |d| d.bg(color(p.background)).shadow(vec![shadow]))
        .child(label.into_any_element())
}

#[must_use]
pub(crate) fn caption(text: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .mb(px(5.))
        .flex_none()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color(p.mute))
        .child(text.into())
}

#[must_use]
pub(crate) fn paragraph(text: &str, hint: &'static str, active: bool, p: Palette) -> Div {
    let caret = if active { "▏" } else { "" };
    let words = if text.is_empty() {
        let hint = div().text_color(color(p.mute)).child(hint);
        div().flex().child(div().child(caret).w(px(3.))).child(hint)
    } else {
        div().child(format!("{text}{caret}"))
    };
    div()
        .flex_none()
        .min_h(px(66.))
        .max_h(px(150.))
        .px(px(13.))
        .py(px(10.))
        .rounded(px(12.))
        .bg(color(p.card))
        .child(words)
}

#[must_use]
pub(crate) fn typing(text: &str, hint: &'static str, active: bool, p: Palette) -> Div {
    let caret = if active { "▏" } else { "" };
    let field = div()
        .flex_none()
        .flex()
        .items_center()
        .px(px(13.))
        .py(px(10.))
        .rounded(px(12.))
        .bg(color(p.card));
    if text.is_empty() {
        let hint = div().text_color(color(p.mute)).child(hint);
        return field.child(div().child(caret).w(px(3.))).child(hint);
    }
    field.child(div().min_w_0().truncate().child(format!("{text}{caret}")))
}
