use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use super::{FEWEST, MOST};
use crate::app::Desk;
use crate::app::sheet::Sheet;
use crate::shared::card::{caption, quiet, typing};
use crate::shared::icons::icon;
use crate::shared::link::random_id;
use crate::shared::style::color;

pub(super) struct NewGroup {
    name: String,
    picked: Vec<String>,
    making: bool,
    problem: Option<String>,
    key: String,
}

impl Default for NewGroup {
    fn default() -> Self {
        Self {
            name: String::new(),
            picked: Vec::new(),
            making: false,
            problem: None,
            key: random_id(),
        }
    }
}

impl NewGroup {
    fn toggle(&mut self, bot: &str) {
        if let Some(at) = self.picked.iter().position(|p| p == bot) {
            self.picked.remove(at);
        } else if self.picked.len() < MOST {
            self.picked.push(bot.to_owned());
        }
    }

    const fn ready(&self) -> bool {
        self.picked.len() >= FEWEST && !self.making
    }
}

impl Sheet for NewGroup {
    fn width(&self) -> f32 {
        440.
    }

    fn text(&mut self) -> Option<&mut String> {
        Some(&mut self.name)
    }

    fn busy(&self) -> bool {
        self.making
    }

    fn submit(&self) -> fn(&mut Desk, &mut Context<Desk>) {
        Desk::make_group
    }

    fn view(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let picked = self.picked.iter();
        let picked = picked.filter_map(|id| desk.home.bots.iter().find(|b| &b.id == id));
        let label = if self.making {
            "Creating…"
        } else {
            "Create group"
        };
        let problem = self.problem.clone();
        div()
            .child(desk.sheet_title("New group", cx))
            .child(desk.stacked(picked, 92.).self_center().mb(px(12.)))
            .child(caption("Name", p))
            .child(typing(
                &self.name,
                "Named after your first message",
                true,
                p,
            ))
            .child(caption(format!("Pick {FEWEST} to {MOST} bots"), p).mt(px(12.)))
            .child(desk.bot_picker(self, cx))
            .children(problem.map(|said| quiet(said, p).mt(px(10.)).text_color(color(p.red))))
            .child(desk.sheet_buttons(label, self.ready(), cx))
    }
}

impl Desk {
    fn make_group(&mut self, cx: &mut Context<Self>) {
        let Some(new) = self.sheet::<NewGroup>().filter(|n| n.ready()) else {
            return;
        };
        new.making = true;
        new.problem = None;
        let (name, bots) = (new.name.trim().to_owned(), new.picked.clone());
        let key = new.key.clone();
        self.call_handled(
            cx,
            async move |c| c.create_group(name, bots, key).await,
            |desk, id, cx| {
                desk.finish_sheet::<NewGroup>();
                desk.reload_home(cx);
                desk.open(id, cx);
            },
            |desk, e, _| {
                if let Some(new) = desk.sheet::<NewGroup>() {
                    new.making = false;
                    new.problem = Some(e.to_string());
                }
            },
        );
        cx.notify();
    }

    fn bot_picker(&self, new: &NewGroup, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let rows = self.home.bots.iter().enumerate().map(|(i, bot)| {
            let on = new.picked.contains(&bot.id);
            let full = !on && new.picked.len() == MOST;
            let tick = div()
                .size(px(22.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .when(!on, |d| d.border_1().border_color(color(p.edge)))
                .when(on, |d| {
                    d.bg(color(p.foreground))
                        .child(icon("check", 14., p.background))
                });
            let id = bot.id.clone();
            self.seat_line(i, bot, tick)
                .id(("pick", i))
                .cursor_pointer()
                .when(full, |d| d.opacity(0.45))
                .aria_label(format!(
                    "{} {}",
                    if on { "Leave out" } else { "Add" },
                    bot.name
                ))
                .on_click(cx.listener(move |desk, _, _, cx| {
                    if let Some(new) = desk.sheet::<NewGroup>() {
                        new.toggle(&id);
                    }
                    cx.notify();
                }))
        });
        div()
            .id("pick-bots")
            .min_h_0()
            .overflow_y_scroll()
            .rounded(px(16.))
            .bg(color(p.card))
            .children(rows)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_is_two_to_five_bots_in_the_order_they_were_picked() {
        let mut new = NewGroup::default();
        new.toggle("b");
        assert!(!new.ready());
        for bot in ["a", "c", "d", "e", "f"] {
            new.toggle(bot);
        }
        assert_eq!(new.picked, ["b", "a", "c", "d", "e"]);
        new.toggle("a");
        assert_eq!(new.picked, ["b", "c", "d", "e"]);
        assert!(new.ready());
        new.making = true;
        assert!(!new.ready());
    }
}
