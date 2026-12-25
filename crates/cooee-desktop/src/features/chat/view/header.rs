use cooee_birds::{BirdCue, BirdLook};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::app::Desk;
use crate::app::portrait::{Opening, figure};
use crate::shared::style::{button, color, floating};

impl Desk {
    pub(super) fn chat_header(&self, name: &str, look: BirdLook, cx: &mut Context<Self>) -> Div {
        let pill = floating(self.palette)
            .id("bird-profile")
            .h(px(44.))
            .max_w_full()
            .pl(px(12.))
            .pr(px(16.))
            .rounded_full()
            .flex()
            .items_center()
            .gap(px(10.))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .aria_label(format!("About {name}"))
            .child(figure(self, "header", look, 24.))
            .child(div().min_w_0().truncate().child(name.to_owned()))
            .on_click(cx.listener(|desk, _, _, cx| {
                if desk.chat.open.is_some() {
                    desk.portrait.profile = !desk.portrait.profile;
                    cx.notify();
                }
            }));
        div()
            .absolute()
            .top(px(14.))
            .left_0()
            .w_full()
            .px(px(64.))
            .flex()
            .justify_center()
            .child(pill)
    }

    pub(super) fn opening_view(&self, state: &Opening, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let pane = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .text_size(px(15.));
        let pane = match &state.failed {
            None => pane.text_color(color(p.mute)).child("Loading…"),
            Some(problem) => {
                let id = state.id.clone();
                pane.child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Couldn’t open this chat"),
                )
                .child(
                    div()
                        .px(px(24.))
                        .text_color(color(p.mute))
                        .child(problem.clone()),
                )
                .child(
                    button("Retry", true, p)
                        .id("retry-open")
                        .mt(px(8.))
                        .on_click(cx.listener(move |desk, _, _, cx| desk.open(id.clone(), cx))),
                )
            }
        };
        pane.child(self.chat_header(&state.name, state.bird, cx))
            .into_any_element()
    }

    pub(super) fn status_line(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (cue, label) = self.activity()?;
        let chat = self.chat.open.as_ref()?;
        if cue == BirdCue::Land && cx.reduce_motion() {
            return None;
        }
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .pl(px(6.))
                .pb(px(14.))
                .text_size(px(14.))
                .text_color(color(self.palette.mute))
                .child(figure(self, "activity", chat.bird, 20.))
                .child(div().min_w_0().flex_1().truncate().child(label))
                .into_any_element(),
        )
    }
}
