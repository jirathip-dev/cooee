use cooee_birds::BirdLook;
use cooee_ffi::models::{
    BotSheet, bird_choices, effort_choices, effort_label, has_model, model_label,
};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, ClickEvent, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels,
    Point, SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};

use super::edit::{Doing, Editing, Typing};
use crate::app::Desk;
use crate::app::sheet::Sheet;
use crate::shared::card::{caption, paragraph, quiet, typing};
use crate::shared::icons::icon;
use crate::shared::menu;
use crate::shared::style::{button, color};
use crate::shared::theme::Palette;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Model,
    Effort,
}

pub(super) struct BotEdit {
    pub(super) on: Editing,
    menu: Option<(Menu, Point<Pixels>)>,
}

impl Sheet for BotEdit {
    fn width(&self) -> f32 {
        500.
    }

    fn text(&mut self) -> Option<&mut String> {
        self.on.text()
    }

    fn lines(&self) -> bool {
        self.on.typing == Typing::About && !self.on.asking
    }

    fn asks(&self) -> bool {
        self.on.asking
    }

    fn next(&mut self) {
        self.on.turn();
    }

    fn back(&mut self) -> bool {
        self.menu.take().is_some() || self.on.back()
    }

    fn busy(&self) -> bool {
        self.on.doing.is_some()
    }

    fn submit(&self) -> fn(&mut Desk, &mut Context<Desk>) {
        Desk::submit_bot
    }

    fn birds(&self) -> Vec<BirdLook> {
        let draft = &self.on.draft;
        let shown = bird_choices(&draft.id, draft.avatar.clone());
        let all = shown.birds.iter().chain(&shown.colors);
        all.map(|c| BirdLook::new(c.bird.species, c.bird.colorway))
            .collect()
    }

    fn view(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        if self.on.asking {
            return self.removing(desk, cx);
        }
        let p = desk.palette;
        let (title, label) = self.on.words();
        let draft = &self.on.draft;
        let name = typing(&draft.name, "Scout", self.on.at(Typing::Name), p)
            .id("bot-name")
            .aria_label("Name")
            .cursor_text()
            .on_click(change(cx, |s| s.on.typing = Typing::Name));
        let hint = "Finds quiet places and checks opening times.";
        let about = paragraph(&draft.about, hint, self.on.at(Typing::About), p)
            .id("bot-about")
            .overflow_y_scroll()
            .aria_label("What it does")
            .cursor_text()
            .on_click(change(cx, |s| s.on.typing = Typing::About));
        div()
            .child(desk.sheet_title(title, cx))
            .child(self.bird_picker(desk, cx))
            .child(caption("Name", p))
            .child(name)
            .child(caption("What it does", p).mt(px(12.)))
            .child(about)
            .child(self.seat(p, cx))
            .children(self.problem(p))
            .child(self.buttons(label, desk, cx))
    }

    fn over(&self, desk: &Desk, cx: &mut Context<Desk>) -> Option<AnyElement> {
        let (open, at) = self.menu?;
        let lines = match open {
            Menu::Model => self.models(desk.palette, cx),
            Menu::Effort => self.efforts(desk.palette, cx),
        };
        let close = cx.listener(|desk, _, _, cx| {
            if let Some(open) = desk.sheet::<BotEdit>() {
                open.menu = None;
            }
            cx.notify();
        });
        Some(menu::popup(at, lines, desk.palette, close))
    }
}

pub(super) fn change(
    cx: &Context<Desk>,
    act: impl Fn(&mut BotEdit) + 'static,
) -> impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    cx.listener(move |desk, _, _, cx| {
        if let Some(open) = desk.sheet::<BotEdit>().filter(|s| !s.busy()) {
            act(open);
        }
        cx.notify();
    })
}

fn picker(what: Menu, label: &str, p: Palette, cx: &mut Context<Desk>) -> Stateful<Div> {
    let open = cx.listener(move |desk, e: &ClickEvent, _, cx| {
        if let Some(sheet) = desk.sheet::<BotEdit>().filter(|s| !s.busy()) {
            sheet.menu = Some((what, e.position()));
        }
        cx.notify();
    });
    let id = match what {
        Menu::Model => "bot-model",
        Menu::Effort => "bot-effort",
    };
    typing(label, "Pick a model", false, p)
        .id(id)
        .cursor_pointer()
        .justify_between()
        .child(icon("open", 14., p.foreground))
        .on_click(open)
}

fn choice(
    label: String,
    on: bool,
    p: Palette,
    cx: &mut Context<Desk>,
    act: impl Fn(&mut Editing) + 'static,
) -> AnyElement {
    let picked = change(cx, move |s| {
        act(&mut s.on);
        s.menu = None;
    });
    menu::line(label, p)
        .when(on, |d| d.child(icon("check", 14., p.foreground)))
        .on_click(picked)
        .into_any_element()
}

impl BotEdit {
    pub(super) fn new(sheet: BotSheet) -> Self {
        Self {
            on: Editing::new(sheet),
            menu: None,
        }
    }

    fn seat(&self, p: Palette, cx: &mut Context<Desk>) -> Div {
        let (draft, plans) = (&self.on.draft, &self.on.was.plans);
        let half = |label, value| {
            div()
                .flex_1()
                .min_w_0()
                .child(caption(label, p))
                .child(value)
        };
        let model = picker(Menu::Model, &model_label(draft, plans), p, cx);
        let effort = picker(Menu::Effort, &effort_label(&draft.effort), p, cx);
        div()
            .flex()
            .flex_none()
            .mt(px(12.))
            .gap(px(10.))
            .child(half("Model", model))
            .child(half("Effort", effort))
    }

    fn models(&self, p: Palette, cx: &mut Context<Desk>) -> Vec<AnyElement> {
        let mut lines = Vec::new();
        for (i, plan) in self.on.was.plans.iter().enumerate() {
            let title = if plan.usable {
                plan.title.clone()
            } else {
                format!("{} · signed out", plan.title)
            };
            let head = quiet(title, p).px(px(11.)).pt(px(8.)).pb(px(3.));
            lines.push(head.into_any_element());
            if !plan.usable {
                continue;
            }
            let own = (String::new(), "Default".to_owned());
            let named = plan.models.iter().map(|m| (m.id.clone(), m.name.clone()));
            for (id, name) in std::iter::once(own).chain(named) {
                let on = has_model(&self.on.draft, plan, &id);
                let pick = move |s: &mut Editing| {
                    if let Some(plan) = s.was.plans.get(i).cloned() {
                        s.pick(&plan, id.clone());
                    }
                };
                let line = choice(name, on, p, cx, pick);
                let key = SharedString::from(format!("plan-{i}-{}", lines.len()));
                lines.push(div().id(key).child(line).into_any_element());
            }
        }
        lines
    }

    fn efforts(&self, p: Palette, cx: &mut Context<Desk>) -> Vec<AnyElement> {
        let draft = &self.on.draft;
        let all = effort_choices(draft, &self.on.was.plans).into_iter();
        let line = |effort: String| {
            let on = draft.effort == effort;
            choice(effort_label(&effort), on, p, cx, move |s| {
                s.draft.effort.clone_from(&effort);
            })
        };
        all.map(line).collect()
    }

    fn problem(&self, p: Palette) -> Option<Div> {
        let said = self.on.problem.clone()?;
        Some(
            quiet(said, p)
                .flex_none()
                .mt(px(10.))
                .text_color(color(p.red)),
        )
    }

    fn buttons(&self, label: &'static str, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let remove = self.on.was.removal.is_some().then(|| {
            button("Remove", false, p)
                .text_color(color(p.red))
                .id("bot-remove")
                .on_click(change(cx, |s| s.on.ask()))
        });
        div()
            .flex()
            .flex_none()
            .items_end()
            .child(div().flex_1().flex().children(remove))
            .child(desk.sheet_buttons(label, self.on.ready(), cx))
    }

    fn removing(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let title = format!("Remove {}?", self.on.was.draft.name);
        let says = self.on.was.removal.clone().unwrap_or_default();
        let label = if self.on.doing == Some(Doing::Remove) {
            "Removing…"
        } else {
            "Remove"
        };
        div()
            .child(desk.sheet_title(title, cx))
            .child(div().mt(px(6.)).child(says))
            .children(self.problem(desk.palette))
            .child(desk.sheet_buttons(label, self.on.ready(), cx))
    }
}

#[cfg(test)]
mod tests {
    use gpui::Keystroke;

    use super::*;

    #[test]
    fn enter_saves_a_bot_and_never_answers_the_remove_question() {
        let mut open = BotEdit::new(BotSheet {
            draft: cooee_ffi::models::BotDraft::default(),
            plans: Vec::new(),
            removal: Some("Its rules go with it.".into()),
        });
        let enters = ["enter", "cmd-enter"].map(|k| Keystroke::parse(k).unwrap());
        assert!(enters.iter().all(|k| open.submits(k)));
        open.on.turn();
        assert!(!open.submits(&enters[0]) && open.submits(&enters[1]));
        open.on.ask();
        assert!(!enters.iter().any(|k| open.submits(k)));
    }
}
