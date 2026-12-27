use std::borrow::Cow;

use gpui::{AssetSource, SharedString, Styled, Svg, px, svg};

use crate::shared::style::color;

static ICONS: &[(&str, &str)] = &[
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
    ("back", r#"<path d="m15 5-7 7 7 7"/>"#),
    (
        "book",
        r#"<path d="M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3z"/>"#,
    ),
    (
        "key",
        r#"<circle cx="8" cy="14" r="4"/><path d="m11 11 8-8M16 6l3 3"/>"#,
    ),
    (
        "touch",
        r#"<path d="M4 14.5c.5-1.4.6-2 .6-3.2a7.4 7.4 0 0 1 14.8 0c0 1.8-.1 3.3-.4 4.7M7.3 18.5c.8-2.2 1-4.2 1-7a3.7 3.7 0 0 1 7.4 0c0 3-.3 5.6-1.1 8M12 11.5c0 3.7-.4 6.5-1.5 9.2"/>"#,
    ),
    (
        "phone",
        r#"<rect x="7" y="3" width="10" height="18" rx="2.5"/><path d="M11 18h2"/>"#,
    ),
    (
        "plug",
        r#"<path d="M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0zM12 17v4"/>"#,
    ),
    (
        "shield",
        r#"<path d="M12 3 5 6v6c0 4 3 7 7 9 4-2 7-5 7-9V6z"/>"#,
    ),
    (
        "spark",
        r#"<path d="M12 4v16M4 12h16M6.5 6.5l11 11M17.5 6.5l-11 11"/>"#,
    ),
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
