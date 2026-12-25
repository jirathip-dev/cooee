use cooee_ffi::client::ChatMove;
use cooee_ffi::models::ChatAbout;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels,
    Point, StatefulInteractiveElement, Styled, anchored, deferred, div, px,
};

use crate::app::{Desk, now_ms};
use crate::features::chat::fields::Field;
use crate::shared::icons::icon;
use crate::shared::style::{color, floating};

type Line = (&'static str, &'static str, Option<ChatMove>);

fn lines(chat: &ChatAbout) -> Vec<Line> {
    let read = if chat.unread {
        ("Mark read", "check", Some(ChatMove::Read))
    } else {
        ("Mark unread", "ring", Some(ChatMove::Unread))
    };
    let pin = chat.pinned.map(|on| {
        let label = if on { "Unpin" } else { "Pin" };
        (label, "pin", Some(ChatMove::Pin { on: !on }))
    });
    let mute = if chat.muted { "Unmute" } else { "Mute" };
    let on = !chat.muted;
    std::iter::once(read)
        .chain(pin)
        .chain([
            (mute, "mute", Some(ChatMove::Mute { on })),
            ("Rename", "pen", None),
            ("Hide", "hide", Some(ChatMove::Hide)),
        ])
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ChatMenu {
    pub(crate) thread: String,
    pub(crate) at: Point<Pixels>,
}

impl Desk {
    pub(crate) fn chat_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.palette;
        let menu = self.home.menu.as_ref()?;
        let chat = ChatAbout::of(self.home.data.as_ref()?, &menu.thread, now_ms())?;
        let rows = lines(&chat).into_iter().map(|(label, glyph, what)| {
            let thread = menu.thread.clone();
            div()
                .id(label)
                .flex()
                .items_center()
                .justify_between()
                .px(px(11.))
                .py(px(8.))
                .rounded(px(9.))
                .cursor_pointer()
                .hover(|d| d.bg(color(p.card)))
                .child(label)
                .child(icon(glyph, 18., p.foreground))
                .on_click(cx.listener(move |desk, _, _, cx| {
                    desk.home.menu = None;
                    match what.clone() {
                        Some(what) => desk.move_chat(&thread, what, cx),
                        None => desk.edit_name(&thread),
                    }
                    cx.notify();
                }))
        });
        let list = floating(p)
            .occlude()
            .w(px(200.))
            .p(px(5.))
            .rounded(px(14.))
            .text_size(px(14.))
            .children(rows);
        let close = cx.listener(|desk, _, _, cx| {
            desk.home.menu = None;
            cx.notify();
        });
        let behind = div()
            .id("menu-behind")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_mouse_down(MouseButton::Left, close)
            .child(
                anchored()
                    .position(menu.at)
                    .snap_to_window_with_margin(px(12.))
                    .child(list),
            );
        Some(deferred(behind).with_priority(1).into_any_element())
    }

    fn move_chat(&mut self, thread: &str, what: ChatMove, cx: &mut Context<Self>) {
        let home = self.home.data.as_ref();
        let bot = home.and_then(|h| ChatAbout::of(h, thread, 0)?.bot);
        let hides = what == ChatMove::Hide;
        let id = thread.to_owned();
        self.call(
            cx,
            async move |c| c.move_chat(id, bot, what).await,
            |desk, (), cx| desk.reload_home(cx),
        );
        if hides && self.chat.showing(thread).is_some() {
            self.new_chat();
        }
    }

    fn edit_name(&mut self, thread: &str) {
        let field = Field::rename(thread);
        let name = self.home.row(thread).map_or_default(|r| r.name.clone());
        self.chat.fields.typed.insert(field.clone(), name);
        self.chat.fields.active = Some(field);
    }

    pub(crate) fn rename_chat(&mut self, field: &Field, cx: &mut Context<Self>) {
        let name = self.chat.fields.typed(field).trim().to_owned();
        self.chat.fields.forget(&field.thread, field.item);
        if !name.is_empty() {
            self.move_chat(&field.thread, ChatMove::Rename { name }, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_offers_the_opposite_of_what_a_chat_is() {
        let words = |chat: &ChatAbout| lines(chat).iter().map(|l| l.0).collect::<Vec<_>>();
        let quiet = ChatAbout {
            unread: false,
            muted: true,
            pinned: Some(true),
            bot: None,
        };
        let want = ["Mark unread", "Unpin", "Unmute", "Rename", "Hide"];
        assert_eq!(words(&quiet), want);
        let chief = ChatAbout {
            unread: true,
            pinned: None,
            ..quiet
        };
        assert_eq!(words(&chief)[..2], ["Mark read", "Unmute"]);
    }
}
