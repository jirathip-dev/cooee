use cooee_ffi::models::PersonaPanelData;
use gpui::{Context, Div, ParentElement, Styled, div, px};

use crate::app::Desk;
use crate::shared::card::{boxed, head, line, quiet};

impl Desk {
    pub(crate) fn skills_section(&self, panel: &PersonaPanelData, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let skills = panel.skills.iter();
        let list = if panel.skills.is_empty() {
            quiet("None yet.", p)
        } else {
            boxed(
                skills.map(|s| line(None, s.name.clone(), s.description.clone(), p)),
                p,
            )
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(7.))
            .child(head("Skills", p).children(self.teach(panel, "skill", "Teach", cx)))
            .child(list)
    }
}
