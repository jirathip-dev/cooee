use cooee_proto::agents::Agent;
use cooee_proto::api::{Archive, Mute, Title};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels,
    Point, StatefulInteractiveElement, Styled, anchored, deferred, div, px,
};
use serde::de::IgnoredAny;

use crate::app::{Desk, now_ms};
use crate::features::chat::fields::Field;
use crate::features::home::state::About;
use crate::shared::icons::icon;
use crate::shared::link::segment;
use crate::shared::style::{color, floating};

const FOREVER: u64 = 253_402_300_799_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Move {
    Unread,
    Read,
    Pin(bool),
    Mute(bool),
    Rename,
    Hide,
}

impl Move {
    fn all(chat: &About) -> Vec<Self> {
        let read = if chat.unread {
            Self::Read
        } else {
            Self::Unread
        };
        let pin = chat.pinned.map(|on| Self::Pin(!on));
        std::iter::once(read)
            .chain(pin)
            .chain([Self::Mute(!chat.muted), Self::Rename, Self::Hide])
            .collect()
    }

    const fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Unread => ("Mark unread", "ring"),
            Self::Read => ("Mark read", "check"),
            Self::Pin(true) => ("Pin", "pin"),
            Self::Pin(false) => ("Unpin", "pin"),
            Self::Mute(true) => ("Mute", "mute"),
            Self::Mute(false) => ("Unmute", "mute"),
            Self::Rename => ("Rename", "pen"),
            Self::Hide => ("Hide", "hide"),
        }
    }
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
        let chat = About::of(self.home.data.as_ref()?, &menu.thread, now_ms())?;
        let rows = Move::all(&chat).into_iter().map(|what| {
            let (label, glyph) = what.label();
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
                    desk.make_move(&thread, what, cx);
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

    fn make_move(&mut self, thread: &str, what: Move, cx: &mut Context<Self>) {
        let bot = self
            .home
            .data
            .as_ref()
            .and_then(|h| About::of(h, thread, 0))
            .and_then(|a| a.bot);
        match (what, bot) {
            (Move::Unread, _) => self.chat_post(thread, "unread", (), cx),
            (Move::Read, _) => self.mark_all_read(thread, cx),
            (Move::Pin(on), Some(bot)) => self.edit_bot(&bot, move |a| a.pinned = on, cx),
            (Move::Pin(_), None) => {}
            (Move::Mute(on), _) => {
                let until = if on { FOREVER } else { 0 };
                self.chat_post(thread, "mute", Mute { until }, cx);
            }
            (Move::Rename, _) => {
                let field = Field::rename(thread);
                let name = self.home.row(thread).map_or_default(|r| r.name.clone());
                self.chat.fields.typed.insert(field.clone(), name);
                self.chat.fields.active = Some(field);
            }
            (Move::Hide, _) => {
                self.chat_post(thread, "archive", Archive { on: true }, cx);
                if self.chat.showing(thread).is_some() {
                    self.new_chat();
                }
            }
        }
    }

    pub(crate) fn rename_chat(&mut self, field: &Field, cx: &mut Context<Self>) {
        let title = self.chat.fields.typed(field).trim().to_owned();
        self.chat.fields.forget(&field.thread, field.item);
        if title.is_empty() {
            return;
        }
        let about = self.home.data.as_ref();
        let about = about.and_then(|h| About::of(h, &field.thread, 0));
        match about.and_then(|a| a.bot) {
            Some(bot) => self.edit_bot(&bot, move |a| a.name = title, cx),
            None => self.chat_post(&field.thread, "title", Title { title }, cx),
        }
    }

    fn chat_post<B: serde::Serialize + Send + Sync + 'static>(
        &self,
        thread: &str,
        route: &str,
        body: B,
        cx: &mut Context<Self>,
    ) {
        let path = format!("/threads/{}/{route}", segment(thread));
        self.call(
            cx,
            async move |c| c.post_typed::<_, IgnoredAny>(&path, body).await,
            |desk, _, cx| desk.reload_home(cx),
        );
    }

    fn mark_all_read(&self, thread: &str, cx: &mut Context<Self>) {
        let path = format!("/threads/{}", segment(thread));
        self.call(
            cx,
            async move |c| {
                let page = format!("{path}/messages");
                let slice: cooee_proto::api::Slice = c.get_typed(&page).await?;
                let item = slice.items.last().map_or(0, |i| i.id);
                let mark = cooee_proto::api::ReadMark { item };
                c.post_typed::<_, IgnoredAny>(&format!("{path}/read"), mark)
                    .await
            },
            |desk, _, cx| desk.reload_home(cx),
        );
    }

    fn edit_bot(
        &self,
        bot: &str,
        change: impl FnOnce(&mut Agent) + 'static,
        cx: &mut Context<Self>,
    ) {
        let path = format!("/personas/{}", segment(bot));
        self.call(
            cx,
            async move |c| {
                let mut agent: Agent = c.get_typed(&path).await?;
                change(&mut agent);
                c.put_typed::<_, IgnoredAny>(&path, agent).await
            },
            |desk, _, cx| desk.reload_home(cx),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_offers_the_opposite_of_what_a_chat_is() {
        let quiet = About {
            unread: false,
            muted: true,
            pinned: Some(true),
            bot: None,
        };
        let moves = [
            Move::Unread,
            Move::Pin(false),
            Move::Mute(false),
            Move::Rename,
            Move::Hide,
        ];
        assert_eq!(Move::all(&quiet), moves);
        let chief = About {
            unread: true,
            pinned: None,
            ..quiet
        };
        assert_eq!(Move::all(&chief)[..2], [Move::Read, Move::Mute(false)]);
    }
}
