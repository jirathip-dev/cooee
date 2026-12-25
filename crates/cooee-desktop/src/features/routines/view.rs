use cooee_proto::api::{Happening, Repeat, RoutineField};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Stateful, StatefulInteractiveElement, Styled, div, px,
};

use super::state::{Doing, Menu, Routine};
use crate::app::Desk;
use crate::app::sheet::Sheet;
use crate::shared::card::{boxed, caption, line, quiet};
use crate::shared::menu;
use crate::shared::style::{button, color, switch};
use crate::shared::theme::Palette;

pub(super) fn wrong(why: String, p: Palette) -> Div {
    quiet(why, p).px_0().mt(px(5.)).text_color(color(p.red))
}

impl Sheet for Routine {
    fn width(&self) -> f32 {
        480.
    }

    fn text(&mut self) -> Option<&mut String> {
        self.typed()
    }

    fn lines(&self) -> bool {
        self.field == RoutineField::Prompt
    }

    fn next(&mut self) {
        self.focus_next();
    }

    fn back(&mut self) -> bool {
        self.menu.take().is_some() || std::mem::take(&mut self.asking)
    }

    fn busy(&self) -> bool {
        self.doing.is_some()
    }

    fn submit(&self) -> fn(&mut Desk, &mut Context<Desk>) {
        Desk::save_routine
    }

    fn view(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let runs = if self.waits {
            self.event_fields(p, cx)
        } else {
            self.schedule_fields(p, cx)
        };
        div()
            .child(self.title(p, cx))
            .child(caption("Runs", p).mt(px(16.)))
            .child(self.kinds(p, cx))
            .child(runs)
            .child(caption("What to do", p).mt(px(14.)))
            .child(self.prompt(p, cx))
            .children(self.fault(Some(RoutineField::Prompt)).map(|w| wrong(w, p)))
            .when(!self.is_new(), |d| {
                d.child(caption("Last runs", p).mt(px(14.)))
                    .child(self.last_runs(p))
            })
            .children(self.fault(None).map(|w| wrong(w, p).mt(px(10.))))
            .child(self.buttons(p, cx))
    }

    fn over(&self, desk: &Desk, cx: &mut Context<Desk>) -> Option<AnyElement> {
        let (open, at) = self.menu?;
        let lines: Vec<AnyElement> = match open {
            Menu::Repeat => {
                let all = self.repeats().into_iter();
                let pick = |r: Repeat| {
                    choice(r.label().to_owned(), desk.palette, cx, move |s| {
                        s.sheet.draft.repeat = r;
                    })
                };
                all.map(pick).collect()
            }
            Menu::Event => {
                let all = self.events().into_iter();
                let pick = |e: Happening| {
                    choice(e.label().to_owned(), desk.palette, cx, move |s| {
                        s.event = Some(e);
                    })
                };
                all.map(pick).collect()
            }
        };
        let close = cx.listener(|desk, _, _, cx| {
            if let Some(open) = desk.sheet::<Routine>() {
                open.menu = None;
            }
            cx.notify();
        });
        Some(menu::popup(at, lines, desk.palette, close))
    }
}

pub(super) fn change(
    cx: &mut Context<Desk>,
    act: impl Fn(&mut Routine) + 'static,
) -> impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    cx.listener(move |desk, _, _, cx| {
        if let Some(open) = desk.sheet::<Routine>().filter(|r| r.doing.is_none()) {
            act(open);
        }
        cx.notify();
    })
}

fn choice(
    label: String,
    p: Palette,
    cx: &mut Context<Desk>,
    act: impl Fn(&mut Routine) + 'static,
) -> AnyElement {
    let picked = change(cx, move |s| {
        act(s);
        s.menu = None;
    });
    menu::line(label, p).on_click(picked).into_any_element()
}

impl Routine {
    pub(super) fn at(&self, field: RoutineField) -> bool {
        self.focus() == Some(field)
    }

    fn title(&self, p: Palette, cx: &mut Context<Desk>) -> Div {
        let name = &self.sheet.draft.name;
        let caret = if self.at(RoutineField::Name) {
            "▏"
        } else {
            ""
        };
        let named = if name.is_empty() {
            let hint = div().text_color(color(p.mute)).child("Name");
            div().flex().child(div().child(caret).w(px(3.))).child(hint)
        } else {
            div().truncate().child(format!("{name}{caret}"))
        };
        let named = named
            .id("routine-name")
            .aria_label("Name")
            .cursor_text()
            .text_size(px(18.))
            .font_weight(FontWeight::BOLD)
            .on_click(change(cx, |s| s.field = RoutineField::Name));
        let about = format!("{} · {}", self.bot.1, self.sheet.next);
        let words = div()
            .flex_1()
            .min_w_0()
            .child(named)
            .child(quiet(about, p).px_0())
            .children(self.fault(Some(RoutineField::Name)).map(|w| wrong(w, p)));
        let on = self.sheet.on;
        let toggle = div()
            .id("routine-on")
            .cursor_pointer()
            .aria_label(if on { "Turn off" } else { "Turn on" })
            .child(switch(on, p))
            .on_click(change(cx, |s| s.sheet.on = !s.sheet.on));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .child(words)
            .when(!self.is_new(), |d| d.child(toggle))
    }

    fn prompt(&self, p: Palette, cx: &mut Context<Desk>) -> Stateful<Div> {
        let d = &self.sheet.draft;
        let caret = if self.at(RoutineField::Prompt) {
            "▏"
        } else {
            ""
        };
        let words = if d.prompt.is_empty() {
            let hint = "List three things for today.";
            let hint = div().text_color(color(p.mute)).child(hint);
            div().flex().child(div().child(caret).w(px(3.))).child(hint)
        } else {
            div().child(format!("{}{caret}", d.prompt))
        };
        div()
            .id("routine-prompt")
            .aria_label("What to do")
            .flex_none()
            .min_h(px(66.))
            .max_h(px(150.))
            .overflow_y_scroll()
            .px(px(13.))
            .py(px(10.))
            .rounded(px(12.))
            .bg(color(p.card))
            .when(d.script, |d| d.text_color(color(p.mute)))
            .child(words)
            .on_click(change(cx, |s| s.field = RoutineField::Prompt))
    }

    fn last_runs(&self, p: Palette) -> AnyElement {
        if self.sheet.runs.is_empty() {
            return quiet("Not run yet.", p).px_0().into_any_element();
        }
        let rows = self.sheet.runs.iter().map(|run| {
            let said = quiet(run.said.clone(), p)
                .max_w(px(290.))
                .px_0()
                .text_right()
                .when(run.failed, |d| d.text_color(color(p.red)));
            line(None, run.when.clone(), "", p).child(said)
        });
        div()
            .id("last-runs")
            .min_h(px(96.))
            .max_h(px(216.))
            .rounded(px(16.))
            .overflow_y_scroll()
            .child(boxed(rows, p))
            .into_any_element()
    }

    fn buttons(&self, p: Palette, cx: &mut Context<Desk>) -> Div {
        let row = div()
            .mt(px(18.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.));
        let delete = |label: &'static str| {
            let red = button(label, false, p).text_color(color(p.red));
            red.when(self.doing.is_some(), |d| d.opacity(0.45))
        };
        if self.asking {
            let label = if self.doing == Some(Doing::Delete) {
                "Deleting…"
            } else {
                "Delete"
            };
            let keep = button("Cancel", false, p).id("routine-keep");
            let gone = delete(label).id("routine-delete");
            return row
                .child(div().flex_1().child("Delete this routine?"))
                .child(keep.on_click(change(cx, |s| s.asking = false)))
                .child(gone.on_click(cx.listener(|desk, _, _, cx| desk.delete_routine(cx))));
        }
        let ask = delete("Delete").id("routine-ask");
        let ask = ask.on_click(change(cx, |s| s.asking = true));
        let cancel = button("Cancel", false, p).id("sheet-cancel");
        let cancel = cancel.on_click(cx.listener(|desk, _, _, cx| {
            desk.dismiss_sheet();
            cx.notify();
        }));
        let saving = self.doing == Some(Doing::Save);
        let save = button(if saving { "Saving…" } else { "Save" }, true, p);
        let stuck = saving || (self.waits && self.event.is_none());
        let save = save
            .id("sheet-submit")
            .when(stuck, |d| d.opacity(0.45))
            .on_click(cx.listener(|desk, _, _, cx| desk.save_routine(cx)));
        row.when(!self.is_new(), |d| d.child(ask))
            .child(div().flex_1())
            .child(cancel)
            .child(save)
    }
}
