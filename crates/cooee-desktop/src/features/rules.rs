use gpui::Div;

use crate::app::Desk;
use crate::shared::card::line;

impl Desk {
    pub(crate) fn rules_line(&self) -> Div {
        line(Some("shield"), "Rules", "Allow, ask and deny", self.palette)
    }
}
