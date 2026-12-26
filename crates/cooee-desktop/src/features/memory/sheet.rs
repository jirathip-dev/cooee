use cooee_ffi::models::{DeviceClock, MemoryNote, PersonaPanelData, note_origin};
use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

use super::notes::{Change, Notes, Page, count};
use crate::app::Desk;
use crate::app::sheet::Sheet;
use crate::shared::card::{boxed, line, link, quiet};
use crate::shared::icons::icon;
use crate::shared::style::{button, color};
use crate::shared::theme::Palette;

struct Memory {
    bot: String,
    name: String,
    notes: Notes,
    scroll: ScrollHandle,
}

impl Sheet for Memory {
    fn width(&self) -> f32 {
        480.
    }

    fn text(&mut self) -> Option<&mut String> {
        self.scroll.scroll_to_bottom();
        self.notes.text()
    }

    fn asks(&self) -> bool {
        matches!(self.notes.page, Page::Clear)
    }

    fn back(&mut self) -> bool {
        self.notes.back()
    }

    fn busy(&self) -> bool {
        self.notes.changing.is_some()
    }

    fn submit(&self) -> fn(&mut Desk, &mut Context<Desk>) {
        Desk::submit_memory
    }

    fn view(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        match &self.notes.page {
            Page::List => self.list(desk, cx),
            Page::Note { old, text } => self.note(old.as_ref(), text, desk, cx),
            Page::Clear => self.clear(desk, cx),
        }
    }
}

impl Memory {
    fn origin(&self, note: &MemoryNote, desk: &Desk) -> String {
        let now = desk.clock();
        let clock = DeviceClock {
            now_ms: now.now_ms,
            offset_min: now.offset_min,
        };
        note_origin(note, &self.name, clock)
    }

    fn problem(&self, p: Palette) -> Option<Div> {
        let said = self.notes.problem.clone()?;
        Some(quiet(said, p).mt(px(10.)).text_color(color(p.red)))
    }

    fn list(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let add = link("add-note", "+ Add", p).on_click(cx.listener(|desk, _, _, cx| {
            desk.in_memory(cx, |notes| notes.open(None));
        }));
        let about = format!("What {} remembers about you.", self.name);
        let top = div()
            .flex()
            .flex_none()
            .justify_between()
            .mt(px(4.))
            .mb(px(9.))
            .text_size(px(13.))
            .line_height(px(18.))
            .child(quiet(about, p))
            .child(add.px(px(4.)));
        let rows = self.notes.all.iter().map(|note| {
            let id = note.id.clone();
            let row = line(
                None,
                note.text.replace('\n', " "),
                self.origin(note, desk),
                p,
            );
            div().child(
                row.child(icon("right", 16., p.mute))
                    .id(SharedString::from(format!("note-{id}")))
                    .cursor_pointer()
                    .on_click(cx.listener(move |desk, _, _, cx| {
                        desk.in_memory(cx, |notes| notes.open(Some(&id)));
                    })),
            )
        });
        let none = self.notes.all.is_empty();
        let list = if none {
            quiet("Nothing yet.", p)
        } else {
            boxed(rows, p)
        };
        let forget = red_button("Forget everything", p)
            .id("forget-everything")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.in_memory(cx, |notes| notes.show(Page::Clear));
            }));
        div()
            .child(desk.sheet_title("Memory", cx))
            .child(top)
            .child(
                div()
                    .id("notes")
                    .min_h_0()
                    .overflow_y_scroll()
                    .rounded(px(16.))
                    .child(list),
            )
            .when(!none, |d| {
                d.child(div().mt(px(18.)).flex().flex_none().child(forget))
            })
    }

    fn note(
        &self,
        old: Option<&MemoryNote>,
        text: &str,
        desk: &Desk,
        cx: &mut Context<Desk>,
    ) -> Div {
        let p = desk.palette;
        let title = if old.is_some() {
            "Edit note"
        } else {
            "New note"
        };
        let field = div()
            .id("note-text")
            .mt(px(12.))
            .min_h(px(66.))
            .max_h(px(260.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(13.))
            .py(px(10.))
            .rounded(px(12.))
            .bg(color(p.card))
            .child(if text.is_empty() {
                let hint = format!("What {} should remember", self.name);
                div()
                    .flex()
                    .child(div().child("▏").w(px(3.)))
                    .child(div().text_color(color(p.mute)).child(hint))
            } else {
                div().child(format!("{text}▏"))
            });
        let forget = old.map(|note| {
            let id = note.id.clone();
            red_button("Forget", p)
                .id("forget-note")
                .on_click(cx.listener(move |desk, _, _, cx| {
                    desk.change_memory(Change::Forget(id.clone()), cx);
                }))
        });
        let saving = matches!(self.notes.changing, Some(Change::Add(_) | Change::Edit(..)));
        let ready = !self.busy() && self.notes.submitted().is_some();
        let label = if saving { "Saving…" } else { "Save" };
        let buttons = div()
            .flex()
            .flex_none()
            .items_end()
            .child(div().flex_1().flex().children(forget))
            .child(desk.sheet_buttons(label, ready, cx));
        let from = old.map(|note| quiet(self.origin(note, desk), p).mt(px(7.)));
        div()
            .child(desk.sheet_title(title, cx))
            .child(field)
            .children(from)
            .children(self.problem(p))
            .child(buttons)
    }

    fn clear(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let notes = count(self.notes.all.len());
        let about = format!("{} loses {notes}. You can’t undo this.", self.name);
        div()
            .child(desk.sheet_title("Forget everything?", cx))
            .child(div().mt(px(6.)).child(about))
            .children(self.problem(p))
            .child(desk.sheet_buttons("Forget everything", !self.busy(), cx))
    }
}

fn red_button(label: &'static str, p: Palette) -> Div {
    button(label, false, p).text_color(color(p.red))
}

impl Desk {
    pub(crate) fn memory_line(&self, panel: &PersonaPanelData, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let open = cx.listener(|desk, _, _, cx| {
            desk.open_memory();
            cx.notify();
        });
        let row = line(Some("book"), "Memory", count(panel.notes.len()), p)
            .child(icon("right", 16., p.mute))
            .id("memory")
            .cursor_pointer()
            .on_click(open);
        div().child(row)
    }

    fn open_memory(&mut self) {
        let Some(panel) = &self.parts.panel.data else {
            return;
        };
        self.open_sheet(Memory {
            bot: panel.persona.id.clone(),
            name: panel.persona.name.clone(),
            notes: Notes::new(panel.notes.clone()),
            scroll: ScrollHandle::new(),
        });
    }

    fn in_memory(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Notes)) {
        if let Some(memory) = self.sheet::<Memory>() {
            act(&mut memory.notes);
        }
        cx.notify();
    }

    fn submit_memory(&mut self, cx: &mut Context<Self>) {
        let change = self.sheet::<Memory>().and_then(|m| m.notes.submitted());
        if let Some(change) = change {
            self.change_memory(change, cx);
        }
    }

    fn change_memory(&mut self, change: Change, cx: &mut Context<Self>) {
        let Some(memory) = self.sheet::<Memory>() else {
            return;
        };
        if !memory.notes.begin(change.clone()) {
            return;
        }
        let bot = memory.bot.clone();
        self.change_bot(
            bot,
            cx,
            async move |c, bot| match change {
                Change::Add(text) => c.add_memory(bot, text).await,
                Change::Edit(id, text) => c.edit_memory(bot, id, text).await,
                Change::Forget(id) => c.delete_memory(bot, id).await.map(|()| None),
                Change::Clear => c.clear_memory(bot).await.map(|()| None),
            },
            |desk, answer, cx| {
                desk.in_memory(cx, |notes| notes.finish(answer.map_err(|e| e.to_string())));
            },
        );
        cx.notify();
    }
}
