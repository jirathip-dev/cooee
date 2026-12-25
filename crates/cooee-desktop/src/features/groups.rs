mod birds;
mod create;
mod mention;
mod menu;
mod order;
mod panel;

pub(crate) use birds::look;
pub(crate) use mention::{Naming, bold};

use gpui::{AnyElement, Context};

use crate::app::Desk;
use crate::features::groups::create::NewGroup;
use crate::features::groups::menu::GroupMenu;
use crate::features::groups::order::SeatOrder;
use crate::features::home::state::Row;

const FEWEST: usize = 2;
const MOST: usize = 5;

#[derive(Default)]
pub(crate) struct Groups {
    pub(crate) naming: Naming,
    menu: Option<GroupMenu>,
    new: Option<NewGroup>,
    order: Option<SeatOrder>,
    problem: Option<String>,
}

impl Groups {
    pub(crate) fn leave(&mut self) {
        self.naming = Naming::default();
        self.order = None;
        self.problem = None;
    }
}

impl Desk {
    pub(crate) fn open_group(&self) -> Option<&Row> {
        self.home.group(&self.chat.open.as_ref()?.thread)
    }

    pub(crate) fn settle_groups(&mut self) {
        if self.groups.order.as_ref().is_some_and(|o| !o.held()) {
            self.groups.order = None;
        }
        if let Some(chat) = &mut self.chat.open
            && let Some(row) = self.home.row(&chat.thread)
        {
            chat.name.clone_from(&row.name);
            chat.title.clone_from(&row.title);
            chat.bird = row.bird;
        }
    }

    pub(crate) fn group_layers(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let layers = [self.new_group(cx), self.group_menu(cx), self.dragging(cx)];
        layers.into_iter().flatten().collect()
    }
}
