use std::sync::Arc;

use gpui::{
    AnyElement, Div, Hsla, ImageSource, IntoElement, ParentElement, RenderImage, Rgba, Styled, div,
    img, px, rgb,
};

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
pub(crate) fn round(glyph: &'static str, card: u32, edge: u32) -> Div {
    div()
        .size(px(36.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(color(card))
        .border_1()
        .border_color(color(edge))
        .text_size(px(21.))
        .child(glyph)
}

pub(crate) struct Tip(pub &'static str, pub crate::shared::theme::Palette);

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

pub(crate) fn mic(tone: u32) -> AnyElement {
    use gpui::{PathBuilder, canvas, point};
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let pt = |x, y| bounds.origin + point(px(x), px(y));
            let mut path = PathBuilder::stroke(px(1.5));
            path.move_to(pt(7., 5.));
            path.curve_to(pt(10., 2.), pt(7., 2.));
            path.curve_to(pt(13., 5.), pt(13., 2.));
            path.line_to(pt(13., 10.));
            path.curve_to(pt(10., 13.), pt(13., 13.));
            path.curve_to(pt(7., 10.), pt(7., 13.));
            path.close();
            path.move_to(pt(4., 9.));
            path.curve_to(pt(10., 16.), pt(4., 16.));
            path.curve_to(pt(16., 9.), pt(16., 16.));
            path.move_to(pt(10., 16.));
            path.line_to(pt(10., 19.));
            if let Ok(path) = path.build() {
                window.paint_path(path, color(tone));
            }
        },
    )
    .size(px(20.))
    .into_any_element()
}

pub(crate) fn waveform(tone: u32) -> Div {
    div().flex().gap(px(2.)).items_center().children(
        [5., 10., 17., 12., 6.]
            .into_iter()
            .map(|height| div().w(px(2.)).h(px(height)).rounded_full().bg(color(tone))),
    )
}

#[must_use]
pub(crate) fn dot(hex: u32, side: f32) -> Div {
    div().size(px(side)).rounded_full().bg(color(hex))
}
