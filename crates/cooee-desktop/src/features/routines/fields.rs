use cooee_proto::api::{Happening, Repeat, RoutineDraft, RoutineField, Weekday};
use gpui::prelude::FluentBuilder;
use gpui::{
    ClickEvent, ClipboardItem, Context, Div, FontWeight, InteractiveElement, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};

use super::state::{Key, Menu, Routine};
use super::view::{change, wrong};
use crate::app::Desk;
use crate::shared::card::{boxed, line, quiet, segment, segments, small, typing};
use crate::shared::icons::icon;
use crate::shared::style::color;
use crate::shared::theme::Palette;
use crate::shared::typing::dots;

fn chip(label: impl Into<SharedString>, on: bool, p: Palette) -> Stateful<Div> {
    let label = label.into();
    div()
        .id(label.clone())
        .flex_1()
        .py(px(7.))
        .rounded(px(10.))
        .cursor_pointer()
        .text_center()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .bg(color(if on { p.foreground } else { p.card }))
        .text_color(color(if on { p.background } else { p.foreground }))
        .child(label)
}

fn chips(all: impl IntoIterator<Item = Stateful<Div>>) -> Div {
    let row = div().flex().gap(px(5.)).children(all);
    div().mt(px(9.)).child(row)
}

fn picker(what: Menu, label: &str, p: Palette, cx: &mut Context<Desk>) -> Stateful<Div> {
    let open = cx.listener(move |desk, e: &ClickEvent, _, cx| {
        if let Some(sheet) = desk.sheet::<Routine>().filter(|r| r.doing.is_none()) {
            sheet.menu = Some((what, e.position()));
        }
        cx.notify();
    });
    typing(label, "", false, p)
        .id(SharedString::from(format!("routine-{what:?}")))
        .cursor_pointer()
        .gap(px(5.))
        .child(icon("open", 12., p.foreground))
        .on_click(open)
}

impl Routine {
    fn entry(
        &self,
        (field, text): (RoutineField, &str),
        hint: &'static str,
        p: Palette,
        cx: &mut Context<Desk>,
    ) -> Stateful<Div> {
        typing(text, hint, self.at(field), p)
            .id(SharedString::from(format!("routine-{field:?}")))
            .aria_label(format!("{field:?}"))
            .cursor_text()
            .on_click(change(cx, move |s| s.field = field))
    }

    fn cell(&self, field: RoutineField, shown: Stateful<Div>, p: Palette) -> Div {
        let why = self.fault(Some(field));
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(shown)
            .children(why.map(|w| wrong(w, p)))
    }

    pub(super) fn kinds(&self, p: Palette, cx: &mut Context<Desk>) -> Div {
        let kinds = [("On a schedule", false), ("When something happens", true)];
        let kinds = kinds.map(|(label, waits)| {
            segment(label, self.waits == waits, p).on_click(change(cx, move |s| s.waits = waits))
        });
        div().flex().flex_none().child(segments(kinds, p))
    }

    pub(super) fn schedule_fields(&self, p: Palette, cx: &mut Context<Desk>) -> Div {
        let d = &self.sheet.draft;
        let repeat = picker(Menu::Repeat, d.repeat.label(), p, cx);
        let mut row = vec![self.cell(RoutineField::Repeat, repeat, p)];
        match d.repeat {
            Repeat::Once => {
                let date = (RoutineField::Date, d.date.as_str());
                let date = self.entry(date, "2026-12-31", p, cx);
                row.push(self.cell(RoutineField::Date, date, p));
            }
            Repeat::Custom => {
                let cron = (RoutineField::Repeat, d.cron.as_str());
                let cron = self.entry(cron, "0 9 * * *", p, cx);
                row.push(div().flex_1().min_w_0().child(cron));
            }
            Repeat::EveryDay | Repeat::Weekly | Repeat::EveryFewHours => {}
        }
        if d.repeat != Repeat::Custom {
            let time = self.entry((RoutineField::Time, &d.time), "7:30", p, cx);
            row.push(self.cell(RoutineField::Time, time, p));
        }
        let row = div().flex().gap(px(10.)).children(row);
        let chips = match d.repeat {
            Repeat::Weekly => Some(self.days(p, cx)),
            Repeat::EveryFewHours => Some(self.hours(p, cx)),
            _ => None,
        };
        div().flex_none().mt(px(9.)).child(row).children(chips)
    }

    fn days(&self, p: Palette, cx: &mut Context<Desk>) -> Div {
        let days = Weekday::ALL.map(|day| {
            let on = self.sheet.draft.days.contains(&day);
            chip(day.label(), on, p).on_click(change(cx, move |s| s.toggle(day)))
        });
        let why = self.fault(Some(RoutineField::Days));
        chips(days).children(why.map(|w| wrong(w, p)))
    }

    fn hours(&self, p: Palette, cx: &mut Context<Desk>) -> Div {
        chips(RoutineDraft::HOURS.map(|n| {
            let on = self.sheet.draft.hours == n;
            chip(format!("{n} h"), on, p).on_click(change(cx, move |s| s.sheet.draft.hours = n))
        }))
    }

    pub(super) fn event_fields(&self, p: Palette, cx: &mut Context<Desk>) -> Div {
        let fields = div().flex_none().mt(px(9.));
        let Some(event) = self.event else {
            let why = "Nothing outside can reach this Mac yet. Set up [hooks] in its config.";
            return fields.child(quiet(why, p));
        };
        let picked = picker(Menu::Event, event.label(), p, cx);
        let mut row = vec![self.cell(RoutineField::Event, picked, p)];
        let d = &self.sheet.draft;
        if event != Happening::Github {
            return fields
                .child(div().flex().children(row))
                .children(self.webhook(p, cx));
        }
        let repo = self.entry((RoutineField::Repo, &d.repo), "owner/name", p, cx);
        row.push(self.cell(RoutineField::Repo, repo, p));
        let hint = "pull_request.opened, push";
        let events = self.entry((RoutineField::Events, &d.events), hint, p, cx);
        let events = self.cell(RoutineField::Events, events, p).mt(px(9.));
        fields
            .child(div().flex().gap(px(10.)).children(row))
            .child(events)
    }

    fn webhook(&self, p: Palette, cx: &mut Context<Desk>) -> Option<Div> {
        let url = self.address()?.to_owned();
        let copy = |id: &'static str, text: String| {
            small("Copy", false, p).id(id).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            })
        };
        let address = line(None, "Address", url.clone(), p).child(copy("copy-address", url));
        let (said, act) = match &self.key {
            Key::Shown(key) => (key.clone(), copy("copy-key", key.clone())),
            Key::Failed(why) => (why.clone(), self.show_key(p, cx)),
            Key::Hidden | Key::Asked => (dots("cooee-routine"), self.show_key(p, cx)),
        };
        let key = line(None, "Key", said, p).child(act);
        Some(boxed([address, key], p).mt(px(9.)))
    }

    fn show_key(&self, p: Palette, cx: &mut Context<Desk>) -> Stateful<Div> {
        small("Show", false, p)
            .id("show-key")
            .when(self.key == Key::Asked, |d| d.opacity(0.45))
            .on_click(cx.listener(|desk, _, _, cx| desk.show_routine_key(cx)))
    }
}
