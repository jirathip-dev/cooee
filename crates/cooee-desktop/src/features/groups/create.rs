use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, StatefulInteractiveElement, Styled, deferred, div, px,
};

use super::{FEWEST, MOST};
use crate::app::Desk;
use crate::shared::icons::icon;
use crate::shared::link::random_id;
use crate::shared::style::{button, color, faded, round};
use crate::shared::typing::typed;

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

impl Desk {
    pub(crate) fn new_group_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(new) = &mut self.groups.new else {
            return false;
        };
        match event.keystroke.key.as_str() {
            "escape" => self.close_new_group(),
            "enter" => self.make_group(cx),
            _ => {
                if let Some(name) = typed(&event.keystroke, new.name.clone(), cx) {
                    new.name = name;
                }
            }
        }
        cx.notify();
        true
    }

    fn close_new_group(&mut self) {
        if self.groups.new.as_ref().is_some_and(|n| !n.making) {
            self.groups.new = None;
        }
    }

    fn make_group(&mut self, cx: &mut Context<Self>) {
        let Some(new) = self.groups.new.as_mut().filter(|n| n.ready()) else {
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
                desk.groups.new = None;
                desk.reload_home(cx);
                desk.open(id, cx);
            },
            |desk, e, _| {
                if let Some(new) = &mut desk.groups.new {
                    new.making = false;
                    new.problem = Some(e.to_string());
                }
            },
        );
        cx.notify();
    }

    pub(super) fn new_group(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let new = self.groups.new.as_ref()?;
        let p = self.palette;
        let picked = new.picked.iter();
        let picked = picked.filter_map(|id| self.home.bots.iter().find(|b| &b.id == id));
        let label = |text: String| {
            div()
                .mb(px(5.))
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color(p.mute))
                .child(text)
        };
        let sheet = div()
            .occlude()
            .w(px(440.))
            .max_h_full()
            .flex()
            .flex_col()
            .p(px(22.))
            .rounded(px(20.))
            .bg(color(p.background))
            .shadow_2xl()
            .text_size(px(15.))
            .line_height(px(21.))
            .child(self.new_group_title(cx))
            .child(self.stacked(picked, 92.).self_center().mb(px(12.)))
            .child(label("Name".to_owned()))
            .child(self.group_name(&new.name))
            .child(label(format!("Pick {FEWEST} to {MOST} bots")).mt(px(12.)))
            .child(self.bot_picker(new, cx))
            .children(new.problem.clone().map(|said| {
                div()
                    .mt(px(10.))
                    .text_size(px(13.))
                    .text_color(color(p.red))
                    .child(said)
            }))
            .child(self.new_group_buttons(new, cx));
        let veil = div()
            .id("new-group")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .p(px(24.))
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(faded(0, 0.38))
            .child(sheet);
        Some(deferred(veil).with_priority(1).into_any_element())
    }

    fn new_group_title(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let close = round(icon("close", 18., p.foreground), p)
            .id("new-group-close")
            .aria_label("Close")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.close_new_group();
                cx.notify();
            }));
        let title = div().text_size(px(18.)).font_weight(FontWeight::BOLD);
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(title.child("New group"))
            .child(close)
    }

    fn group_name(&self, name: &str) -> Div {
        let p = self.palette;
        let field = div()
            .flex_none()
            .flex()
            .items_center()
            .px(px(13.))
            .py(px(10.))
            .rounded(px(12.))
            .bg(color(p.card));
        if name.is_empty() {
            let hint = div()
                .text_color(color(p.mute))
                .child("Named after your first message");
            return field.child(div().child("▏").w(px(3.))).child(hint);
        }
        field.child(div().min_w_0().truncate().child(format!("{name}▏")))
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
                    if let Some(new) = &mut desk.groups.new {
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

    fn new_group_buttons(&self, new: &NewGroup, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let cancel = button("Cancel", false, p).id("new-group-cancel");
        let cancel = cancel.on_click(cx.listener(|desk, _, _, cx| {
            desk.close_new_group();
            cx.notify();
        }));
        let label = if new.making {
            "Creating…"
        } else {
            "Create group"
        };
        let create = button(label, true, p)
            .id("new-group-create")
            .when(!new.ready(), |d| d.opacity(0.45))
            .on_click(cx.listener(|desk, _, _, cx| desk.make_group(cx)));
        div()
            .mt(px(18.))
            .flex()
            .flex_none()
            .justify_end()
            .gap(px(10.))
            .child(cancel)
            .child(create)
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
