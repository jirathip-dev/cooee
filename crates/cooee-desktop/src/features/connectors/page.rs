use cooee_ffi::models::{ConnectorInfo, PersonaPanelData, connector_line};
use gpui::{Context, Div, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, px};

use super::pages::{Bot, Page as Open, Pages};
use super::sheet::{ConnectorSheet, row, sign_in_button, words};
use crate::app::Desk;
use crate::features::settings::Page;
use crate::shared::card::{boxed, head, link, quiet};
use crate::shared::icons::icon;

pub(crate) static PAGE: Page = Page {
    name: "Connectors",
    glyph: "plug",
    load: Desk::load_connectors,
    view: Desk::connectors_page,
};

impl Desk {
    fn connectors_page(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let all = self.parts.connectors.all();
        let rows: Vec<Div> = all.iter().map(|c| self.connector_row(c, cx)).collect();
        let list = match &self.parts.connectors.data {
            Some(_) if rows.is_empty() => Some(quiet("No connectors yet.", p)),
            Some(_) => Some(boxed(rows, p)),
            None => None,
        };
        let add = link("add-connector", "+ Add", p).on_click(cx.listener(|desk, _, _, cx| {
            desk.open_connector_page(Open::Add(String::new()), cx);
        }));
        let top = div()
            .flex()
            .justify_between()
            .text_size(px(15.))
            .line_height(px(21.))
            .child(
                quiet("Services your bots can use.", p)
                    .px_0()
                    .text_size(px(15.)),
            )
            .child(add);
        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(top)
            .children(list)
    }

    fn connector_row(&self, c: &ConnectorInfo, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let says = connector_line(c);
        let name = c.name.clone();
        let label = (c.label.clone(), says.about);
        let open = words(format!("connector-{name}"), Some("plug"), label, p)
            .cursor_pointer()
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.open_connector_page(Open::Connector(name.clone()), cx);
            }));
        let act = match says.sign_in {
            Some(account) => sign_in_button(&c.name, account, p, cx).into_any_element(),
            None => icon("right", 16., p.mute).into_any_element(),
        };
        row(open, act)
    }

    fn manage_connectors(&mut self, choose: Option<String>, cx: &mut Context<Self>) {
        if let Some(panel) = &self.parts.panel.data {
            let bot = Some(Bot::new(&panel.persona));
            let stack = [Open::Bot].into_iter().chain(choose.map(Open::Choose));
            self.open_sheet(ConnectorSheet::new(Pages::new(bot, stack.collect())));
            self.load_connectors(cx);
        }
        cx.notify();
    }

    pub(crate) fn connectors_section(
        &self,
        panel: &PersonaPanelData,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = self.palette;
        let manage =
            link("manage-connectors", "Manage", p).on_click(cx.listener(|desk, _, _, cx| {
                desk.manage_connectors(None, cx);
            }));
        let used = self.parts.connectors.of_bot(&panel.persona.mcp);
        let rows = used.into_iter().filter(|c| c.on).map(|c| {
            let (name, account) = (c.name.clone(), c.sign_in);
            let line = words(format!("used-{name}"), Some("plug"), (c.label, c.about), p)
                .cursor_pointer()
                .on_click(cx.listener(move |desk, _, _, cx| {
                    desk.manage_connectors(Some(name.clone()), cx);
                }));
            let act = match account {
                Some(account) => sign_in_button(&c.name, account, p, cx).into_any_element(),
                None => icon("right", 16., p.mute).into_any_element(),
            };
            row(line, act)
        });
        let rows: Vec<Div> = rows.collect();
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
            .child(head("Connectors", p).child(manage))
            .child(list)
    }
}
