use gpui::{Context, Div, ParentElement, StatefulInteractiveElement, Styled, div, px};

use crate::app::Desk;
use crate::features::settings::Page;
use crate::shared::card::{boxed, line, segment, segments};
use crate::shared::server;
use crate::shared::theme::Palette;

pub(crate) static PAGE: Page = Page {
    name: "Look and sound",
    glyph: "spark",
    load: |_, _| {},
    view: Desk::look_page,
};

const LOOKS: [(&str, Option<bool>); 3] = [
    ("System", None),
    ("Light", Some(false)),
    ("Dark", Some(true)),
];

impl Desk {
    fn look_page(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let choices = LOOKS.map(|(label, dark)| {
            segment(label, self.preferred_dark == dark, p).on_click(cx.listener(
                move |desk, _, window, cx| {
                    desk.preferred_dark = dark;
                    desk.follow_look(window);
                    if Palette::prefer(&server::folder(), dark).is_err() {
                        desk.error = Some("Couldn’t save the look for next time.".into());
                    }
                    cx.notify();
                },
            ))
        });
        let look = line(None, "Look", "", p).child(segments(choices, p));
        div().flex().flex_col().gap(px(9.)).child(boxed([look], p))
    }
}
