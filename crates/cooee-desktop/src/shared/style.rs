use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, BoxShadow, Div, FontWeight, Hsla, ImageSource, IntoElement, ParentElement,
    RenderImage, Rgba, Styled, div, img, px, rgb,
};

use crate::shared::icons::icon;
use crate::shared::theme::Palette;

pub(crate) const FONT: &str = ".SystemUIFont";
pub(crate) const MONO: &str = "Menlo";

#[must_use]
pub(crate) fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

#[must_use]
pub(crate) fn faded(hex: u32, alpha: f32) -> Hsla {
    let mut c: Rgba = rgb(hex);
    c.a = alpha;
    c.into()
}

#[must_use]
pub(crate) fn bird(image: Option<Arc<RenderImage>>, side: f32, placeholder: u32) -> AnyElement {
    match image {
        Some(image) => img(ImageSource::Render(image))
            .size(px(side))
            .into_any_element(),
        None => div()
            .size(px(side * 0.6))
            .m(px(side * 0.2))
            .rounded_full()
            .bg(color(placeholder))
            .into_any_element(),
    }
}

#[must_use]
pub(crate) fn floating(p: Palette) -> Div {
    let (alpha, blur) = if p.dark { (0.45, 12.) } else { (0.10, 10.) };
    div().bg(color(p.glass)).shadow(vec![
        BoxShadow::new(px(0.), px(2.), faded(0, alpha)).blur_radius(px(blur)),
    ])
}

#[must_use]
pub(crate) fn round(glyph: impl IntoElement, p: Palette) -> Div {
    floating(p)
        .size(px(36.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(glyph)
}

fn pill(strong: bool, p: Palette) -> Div {
    let (back, front) = if strong {
        (p.foreground, p.background)
    } else {
        (p.raised, p.foreground)
    };
    div()
        .h(px(36.))
        .px(px(16.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .rounded_full()
        .cursor_pointer()
        .bg(color(back))
        .text_color(color(front))
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
}

#[must_use]
pub(crate) fn button(label: impl Into<gpui::SharedString>, strong: bool, p: Palette) -> Div {
    pill(strong, p).child(div().min_w_0().child(label.into()))
}

#[must_use]
pub(crate) fn touch_button(label: impl Into<gpui::SharedString>, strong: bool, p: Palette) -> Div {
    let ink = if strong { p.background } else { p.foreground };
    pill(strong, p)
        .child(icon("touch", 16., ink))
        .child(div().min_w_0().child(label.into()))
}

#[must_use]
pub(crate) fn switch(on: bool, p: Palette) -> Div {
    let knob = floating(p).size(px(21.)).rounded_full().bg(gpui::white());
    div()
        .w(px(42.))
        .h(px(25.))
        .p(px(2.))
        .flex_none()
        .flex()
        .rounded_full()
        .bg(color(if on { p.green } else { p.edge }))
        .when(on, Styled::justify_end)
        .child(knob)
}

pub(crate) struct Tip(pub &'static str, pub Palette);

impl gpui::Render for Tip {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .px(px(9.))
            .py(px(4.))
            .rounded(px(8.))
            .bg(color(self.1.card))
            .text_color(color(self.1.foreground))
            .border_1()
            .border_color(color(self.1.edge))
            .text_size(px(12.))
            .child(self.0)
    }
}

#[must_use]
pub(crate) fn dot(hex: u32, side: f32) -> Div {
    div().size(px(side)).rounded_full().bg(color(hex))
}
