mod birds;
mod calls;
mod edit;
pub(crate) mod panel;
mod sheet;

use crate::app::Desk;
use crate::shared::style::color;
use cooee_birds::BirdLook;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

impl Desk {
    pub(crate) fn chat_bubble(&self) -> u32 {
        let p = self.palette;
        if let Some(row) = self.visited() {
            return if row.members.is_empty() {
                row.bird.portrait(p.dark).bubble
            } else {
                p.raised
            };
        }
        let new = self.chat.new.as_ref().and_then(|id| self.home.bot(id));
        let look = match (&self.chat.open, new) {
            (Some(chat), _) if self.home.group(&chat.thread).is_some() => return p.raised,
            (Some(chat), _) => chat.bird,
            (None, Some(bot)) => BirdLook::of(bot.persona.avatar.as_deref(), &bot.persona.id),
            (None, None) => return p.raised,
        };
        look.portrait(p.dark).bubble
    }

    pub(crate) fn chat_ink(&self) -> (u32, u32) {
        let p = self.palette;
        if self.open_group().is_some() {
            return (p.foreground, p.background);
        }
        (self.chat_bubble(), p.on_bubble())
    }

    pub(crate) fn inspector(&self, width: f32, wide: bool) -> Stateful<Div> {
        let p = self.palette;
        div()
            .id("persona-inspector")
            .flex()
            .flex_col()
            .flex_none()
            .when(!wide, |d| d.absolute().top_0().right_0().occlude())
            .w(px(width))
            .max_w_full()
            .h_full()
            .bg(color(p.background))
            .border_l_1()
            .border_color(color(p.line))
            .overflow_y_scroll()
            .p(px(16.))
    }

    pub(crate) fn profile_view(&self, wide: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(chat) = &self.chat.open else {
            return div().into_any_element();
        };
        if let Some(group) = self.home.group(&chat.thread) {
            return self.group_panel(group, wide, cx);
        }
        self.bot_panel(chat, wide, cx)
    }
}
