use cooee_ffi::models::PersonaPanelData;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, div, px,
};

use crate::app::Desk;
use crate::shared::card::{boxed, head, line, quiet};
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

    pub(crate) fn routines_section(&self, panel: &PersonaPanelData, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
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
            line(None, routine.name.clone(), when.clone(), p).child(toggle)
        });
        let rows: Vec<_> = rows.collect();
        let list = if rows.is_empty() {
            quiet("None yet.", p)
        } else {
            boxed(rows, p)
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(7.))
            .child(head("Routines", p).children(self.teach(panel, "routine", "+ Add", cx)))
            .child(list)
    }
}
