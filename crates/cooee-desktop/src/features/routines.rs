mod fields;
mod state;
mod view;

use std::sync::Arc;

use cooee_ffi::FfiError;
use cooee_ffi::client::CooeeClient;
use cooee_ffi::models::PersonaPanelData;
use cooee_proto::api::RoutineSheet;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, div, px,
};

use self::state::{Doing, Key, Routine};
use crate::app::Desk;
use crate::shared::card::{boxed, head, line, link, quiet};
use crate::shared::style::switch;

impl Desk {
    fn switch_routine(&mut self, id: &str, cx: &mut Context<Self>) {
        let panel = self.parts.panel.data.as_mut();
        let Some(routine) = panel.and_then(|d| d.routines.iter_mut().find(|r| r.id == id)) else {
            return;
        };
        routine.on = !routine.on;
        let (id, paused) = (routine.id.clone(), !routine.on);
        self.change_shown(cx, async move |c, _| c.set_routine_paused(id, paused).await);
    }

    fn show_routine(
        &mut self,
        thread: String,
        cx: &mut Context<Self>,
        read: impl AsyncFnOnce(Arc<CooeeClient>, String) -> Result<RoutineSheet, FfiError> + 'static,
    ) {
        let bot = self.parts.panel.data.as_ref().map(|d| &d.persona);
        let Some(bot) = bot.map(|b| (b.id.clone(), b.name.clone())) else {
            return;
        };
        self.parts.panel.problem = None;
        let (chat, shown) = (thread.clone(), bot.0.clone());
        self.call_handled(
            cx,
            async move |c| read(c, chat).await,
            move |desk, sheet, _| {
                if desk.parts.panel.shows(&bot.0) && !desk.has_sheet() {
                    desk.open_sheet(Routine::new(thread, bot, sheet));
                }
            },
            move |desk, e, _| {
                if desk.parts.panel.shows(&shown) {
                    desk.parts.panel.problem = Some(e.to_string());
                }
            },
        );
    }

    fn save_routine(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.sheet::<Routine>() else {
            return;
        };
        if let Some(draft) = open.try_save() {
            let (id, thread) = (open.sheet.id.clone(), open.thread.clone());
            let (bot, on) = (open.bot.0.clone(), open.sheet.on);
            let call = async move |c: Arc<CooeeClient>, _| {
                if id.is_empty() {
                    c.create_routine(thread, draft).await
                } else {
                    c.save_routine(id, draft, on).await
                }
            };
            self.change_bot(bot, cx, call, |desk, answer, _| {
                let Some(open) = desk.sheet::<Routine>() else {
                    return;
                };
                match answer {
                    Ok(sheet) => {
                        if open.saved(sheet) {
                            desk.finish_sheet::<Routine>();
                        }
                    }
                    Err(e) => open.failed(&e.to_string()),
                }
            });
        }
        cx.notify();
    }

    fn delete_routine(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.sheet::<Routine>().filter(|r| r.doing.is_none()) else {
            return;
        };
        open.doing = Some(Doing::Delete);
        let (id, bot) = (open.sheet.id.clone(), open.bot.0.clone());
        let call = async move |c: Arc<CooeeClient>, _| c.delete_routine(id).await;
        self.change_bot(bot, cx, call, |desk, answer, _| match answer {
            Ok(()) => desk.finish_sheet::<Routine>(),
            Err(e) => {
                if let Some(open) = desk.sheet::<Routine>() {
                    open.failed(&e.to_string());
                }
            }
        });
        cx.notify();
    }

    fn show_routine_key(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.sheet::<Routine>().filter(|r| r.key != Key::Asked) else {
            return;
        };
        open.key = Key::Asked;
        let id = open.sheet.id.clone();
        let mine = id.clone();
        let show = move |desk: &mut Self, key| {
            let open = desk.sheet::<Routine>();
            if let Some(open) = open.filter(|r| r.sheet.id == mine) {
                open.key = key;
            }
        };
        self.call(
            cx,
            async move |c| Ok(c.routine_key(id).await),
            move |desk, answer, _| {
                let failed = |e: FfiError| Key::Failed(e.to_string());
                show(desk, answer.map_or_else(failed, Key::Shown));
            },
        );
        cx.notify();
    }

    pub(crate) fn routines_section(&self, panel: &PersonaPanelData, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let thread = self.chat.open.as_ref().map(|open| open.thread.clone());
        let rows = panel.routines.iter().map(|routine| {
            let id = routine.id.clone();
            let toggle = div()
                .id(SharedString::from(format!("routine-{id}")))
                .cursor_pointer()
                .aria_label(if routine.on { "Turn off" } else { "Turn on" })
                .child(switch(routine.on, p))
                .on_click(cx.listener(move |desk, _, _, cx| {
                    desk.switch_routine(&id, cx);
                    cx.notify();
                }));
            let when = routine.next.as_ref().unwrap_or(&routine.when);
            let words = line(None, routine.name.clone(), when.clone(), p);
            let words = words.id(SharedString::from(format!("open-{}", routine.id)));
            let words = words.flex_1().min_w_0().pr_0();
            let words = match thread.clone().filter(|_| routine.opens) {
                Some(thread) => {
                    let id = routine.id.clone();
                    words
                        .cursor_pointer()
                        .on_click(cx.listener(move |desk, _, _, cx| {
                            let id = id.clone();
                            desk.show_routine(thread.clone(), cx, async move |c, _| {
                                c.routine(id).await
                            });
                        }))
                }
                None => words,
            };
            div()
                .flex()
                .items_center()
                .pr(px(13.))
                .child(words)
                .child(toggle)
        });
        let rows: Vec<_> = rows.collect();
        let list = if rows.is_empty() {
            quiet("None yet.", p)
        } else {
            boxed(rows, p)
        };
        let add = thread.map(|thread| {
            let new = cx.listener(move |desk, _, _, cx| {
                desk.show_routine(thread.clone(), cx, async move |c, thread| {
                    c.new_routine(thread).await
                });
            });
            link("routine", "+ Add", p).on_click(new)
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(7.))
            .child(head("Routines", p).children(add))
            .child(list)
    }
}
