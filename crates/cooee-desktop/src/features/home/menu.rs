use cooee_ffi::client::ChatMove;
use cooee_ffi::models::ChatAbout;
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, Pixels, Point, StatefulInteractiveElement,
};

use crate::app::{Desk, now_ms};
use crate::features::chat::fields::Field;
use crate::shared::icons::icon;
use crate::shared::menu;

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
        let open = self.home.menu.as_ref()?;
        let chat = ChatAbout::of(self.home.data.as_ref()?, &open.thread, now_ms())?;
        let rows = lines(&chat).into_iter().map(|(label, glyph, what)| {
            let thread = open.thread.clone();
            menu::line(label, p)
                .child(icon(glyph, 18., p.foreground))
                .on_click(cx.listener(move |desk, _, _, cx| {
                    desk.home.menu = None;
                    match what.clone() {
                        Some(what) => desk.move_chat(&thread, what, cx),
                        None => desk.edit_name(Field::rename(&thread)),
                    }
                    cx.notify();
                }))
                .into_any_element()
        });
        let close = cx.listener(|desk, _, _, cx| {
            desk.home.menu = None;
            cx.notify();
        });
        Some(menu::popup(open.at, rows, p, close))
    }

    pub(crate) fn move_chat(&mut self, thread: &str, what: ChatMove, cx: &mut Context<Self>) {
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

    pub(crate) fn edit_name(&mut self, field: Field) {
        let name = self
            .home
            .row(&field.thread)
            .map_or_default(|r| r.name.clone());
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
