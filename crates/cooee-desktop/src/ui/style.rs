//! The look's small pieces: colours from the palette, the fonts, a bird image or its placeholder, a pill button.

use std::sync::Arc;

use gpui::{
    AnyElement, Div, Hsla, ImageSource, IntoElement, ParentElement, RenderImage, Rgba, Styled, div,
    img, px, rgb,
};

/// The UI's font (SF Pro on macOS) and the code font.
pub(crate) const FONT: &str = ".SystemUIFont";
pub(crate) const MONO: &str = "Menlo";

#[must_use]
pub(crate) fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// `hex` at `alpha`.
#[must_use]
pub(crate) fn faded(hex: u32, alpha: f32) -> Hsla {
    let mut c: Rgba = rgb(hex);
    c.a = alpha;
    c.into()
}

/// A bird's image at `side` points, or an empty disc until its first frame is drawn.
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

/// A round icon button (`⚙`, `+`).
#[must_use]
pub(crate) fn round(glyph: &'static str, card: u32, edge: u32) -> Div {
    div()
        .size(px(48.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(color(card))
        .border_1()
        .border_color(color(edge))
        .text_size(px(20.))
        .child(glyph)
}

/// A dot (unread, working).
#[must_use]
pub(crate) fn dot(hex: u32, side: f32) -> Div {
    div().size(px(side)).rounded_full().bg(color(hex))
}
