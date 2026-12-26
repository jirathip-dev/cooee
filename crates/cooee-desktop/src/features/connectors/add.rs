use cooee_ffi::models::{ConnectorInfo, connector_from};
use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

use super::sheet::{ConnectorSheet, row, scrolled, words, wrong};
use crate::app::Desk;
use crate::shared::card::{boxed, caption, small, typing};
use crate::shared::theme::Palette;

impl ConnectorSheet {
    pub(super) fn add(&self, address: &str, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let offered = desk.parts.connectors.catalogue();
        let rows: Vec<Div> = offered.iter().map(|c| self.offer(c, p, cx)).collect();
        let list = (!rows.is_empty()).then(|| boxed(rows, p).into_any_element());
        let label = if self.pages.busy { "Adding…" } else { "Add" };
        let ready = !self.pages.busy && !address.trim().is_empty();
        div()
            .child(desk.sheet_title("Add a connector", cx))
            .child(div().h(px(12.)).flex_none())
            .child(scrolled(list))
            .child(caption("Or type its address", p).mt(px(14.)))
            .child(typing(address, "https://mcp.example.com/mcp", true, p))
            .children(self.wrong("", p))
            .child(desk.sheet_buttons(label, ready, cx))
    }

    fn offer(&self, c: &ConnectorInfo, p: Palette, cx: &mut Context<Desk>) -> Div {
        let name = c.name.clone();
        let says = (c.label.clone(), connector_from(c));
        let add = small("Add", false, p)
            .id(SharedString::from(format!("add-{name}")))
            .when(self.pages.busy, |d| d.opacity(0.45))
            .on_click(cx.listener(move |desk, _, _, cx| desk.add_connector(name.clone(), cx)));
        let why = self.pages.why(&c.name).map(|why| wrong(why, p));
        let line = words(format!("offer-{}", c.name), Some("plug"), says, p);
        div()
            .child(row(line, add))
            .children(why.map(|w| w.px(px(13.)).pb(px(10.))))
    }
}
