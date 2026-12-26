use cooee_ffi::models::Seated;
use gpui::{
    AnyElement, ClickEvent, Context, IntoElement, Pixels, Point, StatefulInteractiveElement,
    Styled, div, point, px,
};

use super::create::NewGroup;
use super::{FEWEST, MOST};
use crate::app::Desk;
use crate::shared::menu;
use crate::shared::style::color;

enum What {
    New,
    Add,
    Seat(String),
}

pub(super) struct GroupMenu {
    what: What,
    at: Point<Pixels>,
}

impl GroupMenu {
    pub(super) const fn seat(bot: String, at: Point<Pixels>) -> Self {
        let what = What::Seat(bot);
        Self { what, at }
    }

    pub(super) const fn add(at: Point<Pixels>) -> Self {
        let what = What::Add;
        Self { what, at }
    }
}

impl Desk {
    pub(crate) fn plus(&mut self, e: &ClickEvent, cx: &mut Context<Self>) {
        let at = e.position() + point(px(0.), px(24.));
        let what = What::New;
        self.groups.menu = Some(GroupMenu { what, at });
        cx.notify();
    }

    fn menu_line(
        &self,
        label: String,
        cx: &mut Context<Self>,
        pick: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        menu::line(label, self.palette)
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.groups.menu = None;
                pick(desk, cx);
                cx.notify();
            }))
            .into_any_element()
    }

    pub(super) fn others(&self, seats: &[Seated]) -> Vec<&Seated> {
        let out = |bot: &&Seated| !seats.iter().any(|s| s.id == bot.id);
        let others = self.home.bots.iter().filter(out);
        others.take_while(|_| seats.len() < MOST).collect()
    }

    pub(super) fn group_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.groups.menu.as_ref()?;
        let lines: Vec<AnyElement> = match &open.what {
            What::New => self.new_lines(cx),
            What::Add => {
                let seats = &self.open_group()?.members;
                let line = |bot: &Seated| {
                    let id = bot.id.clone();
                    self.menu_line(bot.name.clone(), cx, move |desk, cx| {
                        desk.seat(id.clone(), None, cx);
                    })
                };
                self.others(seats).into_iter().map(line).collect()
            }
            What::Seat(bot) => {
                let seats = &self.open_group()?.members;
                let seat = seats.iter().find(|s| &s.id == bot)?;
                let id = bot.clone();
                let label = format!("Remove {}", seat.name);
                vec![self.menu_line(label, cx, move |desk, cx| desk.unseat(id.clone(), cx))]
            }
        };
        let close = cx.listener(|desk, _, _, cx| {
            desk.groups.menu = None;
            cx.notify();
        });
        Some(menu::popup(open.at, lines, self.palette, close))
    }

    fn new_lines(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let bots = self.home.bots.iter().map(|bot| {
            let id = bot.id.clone();
            self.menu_line(bot.name.clone(), cx, move |desk, _| {
                desk.new_chat_for(Some(id.clone()));
            })
        });
        let mut lines: Vec<_> = bots.collect();
        let many = lines.len() >= FEWEST;
        if !lines.is_empty() {
            let rule = div().h(px(1.)).mx(px(11.)).my(px(5.));
            lines.push(rule.bg(color(self.palette.line)).into_any_element());
        }
        lines.push(self.menu_line("New bot".to_owned(), cx, Self::new_bot));
        if many {
            lines.push(self.menu_line("New group".to_owned(), cx, |desk, _| {
                desk.open_sheet(NewGroup::default());
            }));
        }
        lines
    }
}
