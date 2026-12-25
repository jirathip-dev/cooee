use std::borrow::Cow;

use gpui::{AssetSource, SharedString, Styled, Svg, px, svg};

use crate::shared::style::color;

const ICONS: [(&str, &str); 18] = [
    ("plus", r#"<path d="M12 5v14M5 12h14"/>"#),
    (
        "gear",
        r#"<circle cx="12" cy="12" r="3"/><circle cx="12" cy="12" r="6.8"/><path d="M12 2.4v2.8M12 18.8v2.8M2.4 12h2.8M18.8 12h2.8M5.2 5.2l2 2M16.8 16.8l2 2M5.2 18.8l2-2M16.8 7.2l2-2"/>"#,
    ),
    (
        "dots",
        r#"<circle cx="6" cy="12" r="0.8"/><circle cx="12" cy="12" r="0.8"/><circle cx="18" cy="12" r="0.8"/>"#,
    ),
    ("up", r#"<path d="M12 19V5M6 11l6-6 6 6"/>"#),
    ("down", r#"<path d="M12 5v14M6 13l6 6 6-6"/>"#),
    ("close", r#"<path d="M6 6l12 12M18 6 6 18"/>"#),
    ("right", r#"<path d="m9 6 6 6-6 6"/>"#),
    ("open", r#"<path d="m6 9 6 6 6-6"/>"#),
    ("check", r#"<path d="m5 12.5 4.5 4.5L19 7.5"/>"#),
    ("ring", r#"<circle cx="12" cy="12" r="5"/>"#),
    ("pin", r#"<path d="M9 4h6l-1 6 3 3H7l3-3zM12 13v7"/>"#),
    (
        "mute",
        r#"<path d="M6 16V11a6 6 0 0 1 9-5M18 11v5l1.5 2H8M4 4l16 16"/>"#,
    ),
    (
        "bell",
        r#"<path d="M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15zM10 20.5h4"/>"#,
    ),
    ("grip", r#"<path d="M5 7h14M5 12h14M5 17h14"/>"#),
    ("pen", r#"<path d="m5 19 1-4L16 5l3 3L9 18z"/>"#),
    (
        "hide",
        r#"<path d="M3 12s3.5-6 9-6 9 6 9 6-3.5 6-9 6-9-6-9-6zM4 4l16 16"/>"#,
    ),
    (
        "share",
        r#"<path d="M12 15V4M8 7.5 12 3.5l4 4M8 10.5H5.5v9.5h13v-9.5H16"/>"#,
    ),
    (
        "search",
        r#"<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4.5 4.5"/>"#,
    ),
];

pub(crate) struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let found = ICONS.iter().find(|(name, _)| *name == path);
        Ok(found.map(|(_, shape)| {
            let drawn = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{shape}</svg>"#
            );
            Cow::Owned(drawn.into_bytes())
        }))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(ICONS.iter().map(|(name, _)| (*name).into()).collect())
    }
}

#[must_use]
pub(crate) fn icon(name: &'static str, side: f32, ink: u32) -> Svg {
    svg()
        .path(name)
        .flex_none()
        .size(px(side))
        .text_color(color(ink))
}
