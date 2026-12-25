use std::time::Duration;

use cooee_proto::api::Reaction;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, deferred, div, px,
};

use crate::app::Desk;
use crate::features::chat::state::Mark;
use crate::shared::style::floating;

const OFFERED: [&str; 5] = ["👍", "❤️", "😂", "🎉", "👀"];
const DWELL: Duration = Duration::from_millis(300);

#[derive(Debug, Default)]
pub(crate) struct Reacting {
    over: Option<u64>,
    on_picker: bool,
    shown: Option<u64>,
}

impl Reacting {
    fn hover(&mut self, item: u64, on: bool) {
        if on {
            self.over = Some(item);
        } else if self.over == Some(item) {
            self.over = None;
        }
    }

    fn settle(&mut self) -> bool {
        let next = if self.on_picker {
            self.shown
        } else {
            self.over
        };
        let changed = next != self.shown;
        self.shown = next;
        changed
    }
}

impl Desk {
    pub(super) fn reactable(
        &self,
        bubble: Div,
        mark: Option<&Mark>,
        mine: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(mark) = mark.filter(|_| self.found().is_none()) else {
            return bubble.into_any_element();
        };
        let item = mark.item;
        let side = |d: Div, by: f32| {
            if mine {
                d.right(px(by))
            } else {
                d.left(px(by))
            }
        };
        let shown = self.chat.reacting.shown == Some(item);
        let picker = shown.then(|| {
            let picker = side(self.picker(mark, cx).absolute().top(px(-42.)), 6.);
            let hover = cx.listener(|desk, on: &bool, _, cx| {
                desk.chat.reacting.on_picker = *on;
                Self::settle_reactions(cx);
            });
            deferred(picker.id("picker").occlude().on_hover(hover))
        });
        let given = (!mark.emojis.is_empty()).then(|| {
            let given = mark
                .emojis
                .iter()
                .map(|(e, own)| Self::given(item, e, *own, cx));
            let row = floating(self.palette)
                .absolute()
                .bottom(px(-12.))
                .flex()
                .gap(px(3.))
                .px(px(7.))
                .rounded_full()
                .text_size(px(12.))
                .children(given);
            side(row, 10.)
        });
        let room = if given.is_some() { 12. } else { 0. };
        bubble
            .relative()
            .mb(px(room))
            .children(given)
            .children(picker)
            .id(SharedString::from(format!("message-{item}")))
            .on_hover(cx.listener(move |desk, on: &bool, _, cx| {
                desk.chat.reacting.hover(item, *on);
                Self::settle_reactions(cx);
            }))
            .into_any_element()
    }

    fn picker(&self, mark: &Mark, cx: &mut Context<Self>) -> Div {
        let item = mark.item;
        let offered = OFFERED.iter().map(|e| {
            let on = !mark.emojis.iter().any(|(given, own)| given == e && *own);
            div()
                .id(*e)
                .cursor_pointer()
                .child(*e)
                .on_click(cx.listener(move |desk, _, _, cx| desk.react(item, e, on, cx)))
        });
        floating(self.palette)
            .flex()
            .items_center()
            .gap(px(9.))
            .h(px(40.))
            .px(px(14.))
            .rounded_full()
            .text_size(px(18.))
            .children(offered)
    }

    fn given(item: u64, emoji: &str, own: bool, cx: &mut Context<Self>) -> AnyElement {
        let sent = emoji.to_owned();
        div()
            .id(SharedString::from(format!("given-{item}-{emoji}")))
            .cursor_pointer()
            .child(emoji.to_owned())
            .on_click(cx.listener(move |desk, _, _, cx| desk.react(item, &sent, !own, cx)))
            .into_any_element()
    }

    fn react(&mut self, item: u64, emoji: &str, on: bool, cx: &mut Context<Self>) {
        self.chat.reacting = Reacting::default();
        let emoji = emoji.to_owned();
        self.post("react", Reaction { item, emoji, on }, cx);
        cx.notify();
    }

    fn settle_reactions(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DWELL).await;
            this.update(cx, |desk, cx| {
                if desk.chat.reacting.settle() {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picker_stays_while_the_pointer_moves_from_the_message_onto_it() {
        let mut r = Reacting::default();
        r.hover(4, true);
        assert!(r.settle());
        assert_eq!(r.shown, Some(4));
        r.on_picker = true;
        r.hover(4, false);
        assert!(!r.settle(), "still over the picker");
        r.on_picker = false;
        assert!(r.settle());
        assert_eq!(r.shown, None);
    }
}
