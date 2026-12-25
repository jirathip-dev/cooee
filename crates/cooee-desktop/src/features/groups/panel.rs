use cooee_ffi::client::ChatMove;
use cooee_ffi::models::{ChatAbout, Seated};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, StatefulInteractiveElement, Styled, deferred,
    div, px,
};

use super::FEWEST;
use super::menu::GroupMenu;
use super::order::{LINE, SeatOrder};
use crate::app::{Desk, now_ms};
use crate::features::chat::fields::Field;
use crate::features::home::state::Row;
use crate::shared::icons::icon;
use crate::shared::style::{color, round, switch};

impl Desk {
    pub(super) fn seat(&mut self, bot: String, at: Option<u32>, cx: &mut Context<Self>) {
        let Some(thread) = self.open_group().map(|r| r.thread.clone()) else {
            return;
        };
        self.change_group(cx, async move |c| c.seat_bot(thread, bot, at).await);
    }

    pub(super) fn unseat(&mut self, bot: String, cx: &mut Context<Self>) {
        let Some(thread) = self.open_group().map(|r| r.thread.clone()) else {
            return;
        };
        self.change_group(cx, async move |c| c.unseat_bot(thread, bot).await);
    }

    fn change_group(
        &mut self,
        cx: &mut Context<Self>,
        call: impl AsyncFnOnce(
            std::sync::Arc<cooee_ffi::client::CooeeClient>,
        ) -> Result<(), cooee_ffi::FfiError>
        + 'static,
    ) {
        self.groups.problem = None;
        self.call_handled(
            cx,
            call,
            |desk, (), cx| desk.reload_home(cx),
            |desk, e, _| {
                desk.groups.order = None;
                desk.groups.problem = Some(e.to_string());
            },
        );
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        let Some(order) = &mut self.groups.order else {
            return;
        };
        let bot = order.bot.clone();
        match order.drop().and_then(|at| u32::try_from(at).ok()) {
            Some(at) => self.seat(bot, Some(at), cx),
            None => self.groups.order = None,
        }
        cx.notify();
    }

    pub(super) fn dragging(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.groups.order.as_ref().filter(|o| o.held())?;
        let cover = div()
            .id("dragging")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .cursor_grabbing()
            .on_mouse_move(cx.listener(|desk, e: &MouseMoveEvent, _, cx| {
                if let Some(order) = &mut desk.groups.order {
                    order.drag(e.position.y);
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|desk, _, _, cx| desk.let_go(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|desk, _, _, cx| desk.let_go(cx)),
            );
        Some(deferred(cover).with_priority(2).into_any_element())
    }

    pub(super) fn seat_line(&self, i: usize, seat: &Seated, end: impl IntoElement) -> Div {
        let p = self.palette;
        let job = (!seat.job.is_empty()).then(|| {
            div()
                .truncate()
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(color(p.mute))
                .child(seat.job.clone())
        });
        let words = div()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(seat.name.clone()),
            )
            .children(job);
        div()
            .h(px(LINE))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(16.))
            .pl(px(19.))
            .pr(px(13.))
            .when(i > 0, |d| d.border_t_1().border_color(color(p.edge)))
            .child(self.seat_bird(seat, 22.))
            .child(words)
            .child(end)
    }

    fn seats(&self, row: &Row, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let order = self.groups.order.as_ref();
        let order = order.filter(|o| o.thread == row.thread);
        let seats = order.map_or(&row.members, |o| &o.seats);
        let lines = seats.iter().enumerate().map(|(i, seat)| {
            let (grabbed, clicked) = (seat.id.clone(), seat.id.clone());
            let few = seats.len() <= FEWEST;
            let grip = div()
                .id(("grip", i))
                .p(px(10.))
                .mr(px(-10.))
                .cursor_grab()
                .aria_label(format!("Move {}", seat.name))
                .child(icon("grip", 18., p.mute))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |desk, e: &MouseDownEvent, _, cx| {
                        desk.grab(&grabbed, e);
                        cx.notify();
                    }),
                );
            let line = self.seat_line(i, seat, grip).when(!few, |d| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |desk, e: &MouseDownEvent, _, cx| {
                        desk.groups.menu = Some(GroupMenu::seat(clicked.clone(), e.position));
                        cx.notify();
                    }),
                )
            });
            match order.filter(|o| o.held() && o.bot == seat.id) {
                Some(o) => {
                    let line = line.relative().top(px(o.offset)).rounded(px(16.));
                    let line = line.border_color(gpui::transparent_black());
                    deferred(line.bg(color(p.raised))).into_any_element()
                }
                None => line.into_any_element(),
            }
        });
        div()
            .flex_none()
            .rounded(px(16.))
            .bg(color(p.card))
            .children(lines)
    }

    fn grab(&mut self, bot: &str, e: &MouseDownEvent) {
        self.groups.order = self
            .open_group()
            .and_then(|r| SeatOrder::new(&r.thread, &r.members, bot, e.position.y));
    }

    pub(crate) fn group_panel(&self, row: &Row, wide: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let quiet = |text: &'static str| {
            div()
                .px(px(4.))
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(color(p.mute))
                .child(text)
        };
        let add = (!self.others(&row.members).is_empty()).then(|| {
            div()
                .id("add-bot")
                .cursor_pointer()
                .text_color(color(p.link))
                .child("+ Add")
                .on_click(cx.listener(|desk, e: &gpui::ClickEvent, _, cx| {
                    desk.groups.menu = Some(GroupMenu::add(e.position()));
                    cx.notify();
                }))
        });
        let bots = div()
            .flex()
            .justify_between()
            .px(px(4.))
            .pt(px(8.))
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().text_color(color(p.mute)).child("Bots"))
            .children(add);
        self.inspector(320., wide)
            .gap(px(7.))
            .text_size(px(15.))
            .line_height(px(21.))
            .child(self.group_header(row, cx))
            .child(bots)
            .child(self.seats(row, cx))
            .child(quiet("They answer in this order. Drag to change it."))
            .child(self.mute_line(row, cx))
            .child(quiet("Each bot keeps its own memory, rules and sign-ins."))
            .children(self.groups.problem.clone().map(|said| {
                div()
                    .px(px(4.))
                    .text_size(px(13.))
                    .text_color(color(p.red))
                    .child(said)
            }))
            .into_any_element()
    }

    fn group_header(&self, row: &Row, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let title = Field::title(&row.thread);
        let rename = |field: Field| {
            cx.listener(move |desk: &mut Self, _: &gpui::ClickEvent, _, cx| {
                desk.edit_name(field.clone());
                cx.notify();
            })
        };
        let pen = round(icon("pen", 18., p.foreground), p)
            .id("rename-group")
            .aria_label("Rename")
            .on_click(rename(title.clone()));
        let name = div()
            .id("group-name")
            .max_w_full()
            .truncate()
            .cursor_pointer()
            .text_size(px(20.))
            .line_height(px(28.))
            .font_weight(FontWeight::BOLD)
            .child(row.name.clone())
            .on_click(rename(title.clone()));
        let close = round(icon("close", 18., p.foreground), p)
            .id("group-close")
            .aria_label("Close panel")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.portrait.profile = false;
                cx.notify();
            }));
        let name = if self.chat.fields.active.as_ref() == Some(&title) {
            let field = self.field(title, "Name", false, cx);
            div().w_full().child(field).into_any_element()
        } else {
            name.into_any_element()
        };
        let bots = format!("{} bots", row.members.len());
        let about = div()
            .flex()
            .flex_col()
            .items_center()
            .mt(px(-34.))
            .child(self.stacked(&row.members, 84.))
            .child(name)
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(color(p.mute))
                    .child(bots),
            );
        let tops = div().flex().justify_between().child(pen).child(close);
        div().flex_none().child(tops).child(about)
    }

    fn mute_line(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let home = self.home.data.as_ref();
        let chat = home.and_then(|h| ChatAbout::of(h, &row.thread, now_ms()));
        let muted = chat.is_some_and(|c| c.muted);
        let thread = row.thread.clone();
        div()
            .id("mute-group")
            .cursor_pointer()
            .aria_label(if muted { "Unmute" } else { "Mute" })
            .mt(px(8.))
            .h(px(48.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(11.))
            .px(px(13.))
            .rounded(px(16.))
            .bg(color(p.card))
            .child(icon("bell", 18., p.foreground))
            .child(div().flex_1().font_weight(FontWeight::MEDIUM).child("Mute"))
            .child(switch(muted, p))
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.move_chat(&thread, ChatMove::Mute { on: !muted }, cx);
            }))
            .into_any_element()
    }
}
