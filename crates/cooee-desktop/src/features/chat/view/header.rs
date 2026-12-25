use cooee_birds::{BirdCue, BirdLook};
use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Stateful, StatefulInteractiveElement, Styled, div, point, px,
};

use crate::app::Desk;
use crate::app::portrait::{Opening, figure};
use crate::features::home::menu::ChatMenu;
use crate::shared::icons::icon;
use crate::shared::style::{button, color, floating, round};

impl Desk {
    pub(crate) fn chat_pill(&self, name: &str, birds: Div) -> Stateful<Div> {
        floating(self.palette)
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
            .child(birds)
            .child(div().min_w_0().truncate().child(name.to_owned()))
    }

    pub(super) fn chat_header(
        &self,
        thread: &str,
        (name, look): (&str, BirdLook),
        cx: &mut Context<Self>,
    ) -> Div {
        let birds = match self.home.group(thread) {
            Some(group) => self.pill_bird(group),
            None => figure(self, "header", look, 24.),
        };
        let pill = self
            .chat_pill(name, birds)
            .cursor_pointer()
            .aria_label(format!("About {name}"))
            .on_click(cx.listener(|desk, _, _, cx| {
                if desk.chat.open.is_some() {
                    let shown = desk.portrait.profile;
                    desk.close_panel();
                    desk.portrait.profile = !shown;
                    desk.files.open = None;
                    cx.notify();
                }
            }));
        let thread = self.chat.open.as_ref().map(|c| c.thread.as_str());
        self.head(pill, thread, cx)
    }

    pub(crate) fn head(
        &self,
        pill: Stateful<Div>,
        thread: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .absolute()
            .top(px(14.))
            .left_0()
            .w_full()
            .px(px(64.))
            .flex()
            .justify_center()
            .child(pill)
            .children(thread.map(|id| self.menu_button(id, cx)))
    }

    fn menu_button(&self, thread: &str, cx: &mut Context<Self>) -> AnyElement {
        let thread = thread.to_owned();
        round(icon("dots", 21., self.palette.foreground), self.palette)
            .absolute()
            .top(px(4.))
            .right(px(16.))
            .id("chat-menu")
            .aria_label("Chat menu")
            .on_click(cx.listener(move |desk, e: &ClickEvent, _, cx| {
                let at = e.position() + point(px(0.), px(24.));
                let thread = thread.clone();
                desk.home.menu = Some(ChatMenu { thread, at });
                cx.notify();
            }))
            .into_any_element()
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
        pane.child(self.chat_header(&state.id, (&state.name, state.bird), cx))
            .into_any_element()
    }

    pub(super) fn status_line(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let now = self.activity()?;
        if now.cue == BirdCue::Land && cx.reduce_motion() {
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
                .child(figure(self, "activity", now.bird, 20.))
                .child(div().min_w_0().flex_1().truncate().child(now.words))
                .into_any_element(),
        )
    }
}
