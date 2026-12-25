use crate::app::Desk;
use crate::shared::icons::icon;
use crate::shared::style::color;
use cooee_birds::BirdLook;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Stateful,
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
        let p = self.palette;
        let Some(chat) = &self.chat.open else {
            return div().into_any_element();
        };
        if let Some(group) = self.home.group(&chat.thread) {
            return self.group_panel(group, wide, cx);
        }
        let close = div()
            .id("profile-close")
            .cursor_pointer()
            .aria_label("Close profile")
            .px(px(10.))
            .child(icon("close", 16., p.foreground))
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.portrait.profile = false;
                cx.notify();
            }));
        self.inspector(272., wide)
            .items_center()
            .gap(px(14.))
            .child(div().w_full().flex().justify_end().child(close))
            .child(self.interactive_bird(&chat.name, chat.bird, cx))
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(19.))
                    .child(chat.name.clone()),
            )
            .children((chat.title != chat.name).then(|| {
                div()
                    .max_w_full()
                    .text_size(px(14.))
                    .text_color(color(p.mute))
                    .child(chat.title.clone())
            }))
            .child(self.profile_detail(chat, cx))
            .into_any_element()
    }

    fn profile_detail(
        &self,
        chat: &crate::features::chat::state::Chat,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        let thread = self
            .home
            .data
            .as_ref()
            .and_then(|h| h.threads.iter().find(|t| t.id == chat.thread));
        let person = thread.and_then(|t| self.home.bot(&t.persona));
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.))
            .max_w_full()
            .children(person.map(|per| {
                let id = per.persona.id.clone();
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(20.))
                    .child(
                        div()
                            .text_color(color(p.mute))
                            .text_size(px(13.))
                            .child(per.persona.model.clone()),
                    )
                    .child(
                        div()
                            .id("new-chat-with-bird")
                            .cursor_pointer()
                            .rounded_full()
                            .px(px(16.))
                            .py(px(8.))
                            .bg(color(p.card))
                            .child("New chat")
                            .on_click(cx.listener(move |desk, _, _, cx| {
                                desk.new_chat_for(Some(id.clone()));
                                cx.notify();
                            })),
                    )
            }))
            .into_any_element()
    }
}
