use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels,
    StatefulInteractiveElement, Styled, px,
};

use crate::app::Desk;
use crate::shared::style::round;

fn near_end(offset: Pixels, extent: Pixels) -> bool {
    extent + offset <= px(48.)
}

impl Desk {
    pub(crate) fn following(&self) -> bool {
        near_end(self.chat.scroll.offset().y, self.chat.scroll.max_offset().y)
    }

    pub(crate) fn with_latest_arrow(
        &self,
        body: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        gpui::div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(body)
            .children(self.latest_arrow(cx))
            .into_any_element()
    }

    fn latest_arrow(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.following() {
            return None;
        }
        let p = self.palette;
        Some(
            round("↓", p.card, p.edge)
                .id("jump-latest")
                .aria_label("Jump to latest")
                .cursor_pointer()
                .tab_stop(true)
                .absolute()
                .self_center()
                .bottom(px(8.))
                .size(px(44.))
                .on_click(cx.listener(|desk, _, _, cx| {
                    let mut offset = desk.chat.scroll.offset();
                    offset.y = -desk.chat.scroll.max_offset().y;
                    desk.chat.scroll.set_offset(offset);
                    desk.chat.scroll.scroll_to_bottom();
                    cx.notify();
                }))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_appears_only_when_the_reader_leaves_the_following_zone() {
        assert!(near_end(px(0.), px(0.)));
        assert!(!near_end(px(0.), px(800.)));
        assert!(!near_end(px(-751.), px(800.)));
        assert!(near_end(px(-752.), px(800.)));
        assert!(near_end(px(-800.), px(800.)));
        assert!(near_end(px(-800.), px(765.)));
    }
}
