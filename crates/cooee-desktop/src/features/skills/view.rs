use cooee_ffi::models::{LinkedSkill, SkillItem, skill_title};
use gpui::{
    App, Context, Div, InteractiveElement, IntoElement, Keystroke, ParentElement, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};

use super::field::Field;
use super::state::{Change, Edit, Page, Part, Skills};
use super::words::Words;
use crate::app::Desk;
use crate::app::sheet::Sheet;
use crate::shared::card::{boxed, caption, line, quiet, small};
use crate::shared::icons::icon;
use crate::shared::style::{button, color};
use crate::shared::theme::Palette;
use crate::shared::typing::typed;

pub(super) struct SkillSheet {
    pub(super) bot: (String, String),
    pub(super) skills: Skills,
    thread: Option<String>,
    scroll: ScrollHandle,
}

impl Sheet for SkillSheet {
    fn width(&self) -> f32 {
        480.
    }

    fn text(&mut self) -> Option<&mut String> {
        None
    }

    fn lines(&self) -> bool {
        self.skills.lines()
    }

    fn asks(&self) -> bool {
        matches!(&self.skills.page, Page::Edit(edit) if edit.asking)
    }

    fn edit(&mut self, k: &Keystroke, cx: &App) {
        let lines = self.skills.lines();
        let Some(words) = self.skills.words() else {
            return;
        };
        if !words.step(&k.key, k.modifiers.platform) {
            let before = words.split().0.to_owned();
            let before = if k.key == "enter" {
                Some(before + "\n")
            } else {
                typed(k, before, lines, cx)
            };
            let Some(before) = before else {
                return;
            };
            words.before(&before);
        }
        if lines {
            self.scroll.scroll_to_item(words.line().0);
        }
    }

    fn next(&mut self) {
        self.skills.next();
    }

    fn back(&mut self) -> bool {
        self.skills.back()
    }

    fn busy(&self) -> bool {
        self.skills.changing.is_some()
    }

    fn submit(&self) -> fn(&mut Desk, &mut Context<Desk>) {
        Desk::submit_skill
    }

    fn view(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        match &self.skills.page {
            Page::Ways => self.ways(desk, cx),
            Page::Link => self.link(desk, cx),
            Page::Linked(shown) => self.linked(shown, desk, cx),
            Page::Edit(edit) if edit.asking => self.remove(edit, desk, cx),
            Page::Edit(edit) => self.edit_page(edit, desk, cx),
        }
    }
}

impl SkillSheet {
    pub(super) fn new(bot: (String, String), thread: Option<String>, skills: Skills) -> Self {
        Self {
            bot,
            skills,
            thread,
            scroll: ScrollHandle::new(),
        }
    }

    fn problem(&self, p: Palette) -> Option<Div> {
        let said = self.skills.problem.clone()?;
        Some(quiet(said, p).mt(px(10.)).text_color(color(p.red)))
    }

    fn way(id: &'static str, title: &'static str, about: String, p: Palette) -> Stateful<Div> {
        line(None, title, about, p)
            .child(icon("right", 16., p.mute))
            .id(id)
            .cursor_pointer()
    }

    fn ways(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let name = &self.bot.1;
        let asking = matches!(self.skills.changing, Some(Change::Teach(_)));
        let teach = self.thread.clone().map(|thread| {
            let about = if asking {
                "Asking…".to_owned()
            } else {
                format!("{name} writes it, and you approve it.")
            };
            let row = Self::way("teach-chat", "From this chat", about, p);
            div().child(row.on_click(cx.listener(move |desk, _, _, cx| {
                desk.change_skill(Change::Teach(thread.clone()), cx);
            })))
        });
        let about = "One from skills.sh or GitHub.".to_owned();
        let link = Self::way("teach-link", "From a link", about, p);
        let link = div().child(link.on_click(cx.listener(|desk, _, _, cx| {
            desk.in_skills(cx, |sheet| sheet.skills.show(Page::Link));
        })));
        let rows = self.skills.library.iter().map(|s| self.offer(s, p, cx));
        let rows: Vec<Div> = rows.collect();
        let library = (!rows.is_empty()).then(|| {
            div()
                .id("library")
                .min_h_0()
                .overflow_y_scroll()
                .rounded(px(16.))
                .child(boxed(rows, p))
        });
        let head = library.is_some().then(|| caption("Library", p));
        div()
            .child(desk.sheet_title(format!("Teach {name} a skill"), cx))
            .child(boxed(teach.into_iter().chain([link]), p).mt(px(12.)))
            .children(self.problem(p))
            .children(head.map(|h| h.mt(px(16.)).px(px(4.))))
            .children(library)
    }

    fn offer(&self, skill: &SkillItem, p: Palette, cx: &mut Context<Desk>) -> Div {
        let change = Change::Library(skill.name.clone());
        let adding = self.skills.changing.as_ref() == Some(&change);
        let add = small(if adding { "Adding…" } else { "Add" }, false, p)
            .id(SharedString::from(format!("add-{}", skill.name)))
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.change_skill(change.clone(), cx);
            }));
        line(None, skill_title(&skill.name), skill.description.clone(), p).child(add)
    }

    fn link(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let field = Field {
            id: "skill-link",
            label: "Link",
            hint: "https://skills.sh/…".to_owned(),
            words: &self.skills.link,
            active: !self.busy(),
            part: None,
        };
        let about = "You see the skill before it is added.";
        let label = if self.busy() { "Reading…" } else { "Show" };
        let ready = !self.busy() && self.skills.submitted().is_some();
        div()
            .child(desk.sheet_title("From a link", cx))
            .child(field.view(None, p, cx).mt(px(12.)))
            .child(quiet(about, p).mt(px(7.)))
            .children(self.problem(p))
            .child(desk.sheet_buttons(label, ready, cx))
    }

    fn linked(&self, shown: &LinkedSkill, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let skill = &shown.skill;
        let text = div()
            .id("linked-text")
            .min_h_0()
            .max_h(px(320.))
            .overflow_y_scroll()
            .px(px(13.))
            .py(px(10.))
            .rounded(px(12.))
            .bg(color(p.card))
            .child(skill.body.clone());
        let source = shown.source.clone();
        let open = div()
            .id("linked-source")
            .mt(px(7.))
            .flex_none()
            .cursor_pointer()
            .on_click(move |_, _, cx| cx.open_url(&source))
            .child(quiet("Open its page", p).text_color(color(p.link)));
        let label = if self.busy() { "Adding…" } else { "Add" };
        div()
            .child(desk.sheet_title(skill_title(&skill.name), cx))
            .child(quiet(skill.description.clone(), p).px_0().mt(px(2.)))
            .child(caption("What it says", p).mt(px(14.)))
            .child(text)
            .child(open)
            .children(self.problem(p))
            .child(desk.sheet_buttons(label, !self.busy(), cx))
    }

    fn field<'a>(&self, edit: &'a Edit, part: Part, words: &'a Words) -> Field<'a> {
        let (id, label, hint) = match part {
            Part::Name => ("skill-name", "Name", "Trip notes".to_owned()),
            Part::When => (
                "skill-when",
                "When to use it",
                format!("When {} uses it", self.bot.1),
            ),
            Part::Text => (
                "skill-text",
                "What it says",
                format!("What {} does, step by step", self.bot.1),
            ),
        };
        Field {
            id,
            label,
            hint,
            words,
            active: edit.part == part && !self.busy(),
            part: Some(part),
        }
    }

    fn edit_page(&self, edit: &Edit, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let name = self.field(edit, Part::Name, &edit.name);
        let when = self.field(edit, Part::When, &edit.when);
        let text = self.field(edit, Part::Text, &edit.text);
        let ask = button("Remove", false, p)
            .text_color(color(p.red))
            .id("ask-remove")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.in_skills(cx, |sheet| sheet.skills.ask(true));
            }));
        let label = if self.busy() { "Saving…" } else { "Save" };
        let ready = !self.busy() && self.skills.submitted().is_some();
        let buttons = div()
            .flex()
            .flex_none()
            .items_end()
            .child(div().flex_1().flex().child(ask))
            .child(desk.sheet_buttons(label, ready, cx));
        let used = format!("When {} uses it", self.bot.1);
        div()
            .child(desk.sheet_title(skill_title(&edit.old.name), cx))
            .child(caption("Name", p).mt(px(12.)))
            .child(name.view(None, p, cx))
            .child(caption(used, p).mt(px(14.)))
            .child(when.view(None, p, cx))
            .child(caption("What it says", p).mt(px(14.)))
            .child(text.view(Some(&self.scroll), p, cx).into_any_element())
            .children(self.problem(p))
            .child(buttons)
    }

    fn remove(&self, edit: &Edit, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let skill = skill_title(&edit.old.name);
        let about = format!(
            "{} stops using it, and its text is deleted. You can’t undo this.",
            self.bot.1
        );
        let label = if self.busy() { "Removing…" } else { "Remove" };
        div()
            .child(desk.sheet_title(format!("Remove {skill}?"), cx))
            .child(div().mt(px(6.)).child(about))
            .children(self.problem(p))
            .child(desk.sheet_buttons(label, !self.busy(), cx))
    }
}
