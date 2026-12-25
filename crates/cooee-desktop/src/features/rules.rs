use cooee_ffi::models::PersonaPanelData;
use gpui::{Context, Div};

use crate::app::Desk;
use crate::shared::card::line;

impl Desk {
    pub(crate) fn rules_line(&self, _: &PersonaPanelData, _: &mut Context<Self>) -> Div {
        line(Some("shield"), "Rules", "Allow, ask and deny", self.palette)
    }
}
