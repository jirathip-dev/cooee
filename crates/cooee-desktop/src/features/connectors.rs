use cooee_ffi::models::{ConnectorInfo, ConnectorPick, PersonaPanelData};
use gpui::{Context, Div, ParentElement, StatefulInteractiveElement, Styled, div, px};

use crate::app::Desk;
use crate::features::settings::Page;
use crate::shared::card::{boxed, head, line, link, quiet};

pub(crate) static PAGE: Page = Page {
    name: "Connectors",
    glyph: "plug",
    load: Desk::load_connectors,
    view: Desk::connectors_page,
};

#[derive(Default)]
pub(crate) struct Connectors {
    rows: Vec<ConnectorInfo>,
}

fn named(server: &str) -> String {
    let mut letters = server.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

fn state(row: &ConnectorInfo) -> &'static str {
    let out = row.accounts.iter().any(|a| a.state != "signed_in");
    if row.auth != "none" && (row.accounts.is_empty() || out) {
        "Signed out"
    } else {
        "Ready"
    }
}

impl Desk {
    fn load_connectors(&self, cx: &mut Context<Self>) {
        self.call(
            cx,
            async |c| c.connectors().await,
            |desk, data, _| desk.parts.connectors.rows = data.connectors,
        );
    }

    fn connectors_page(&self, _: &mut Context<Self>) -> Div {
        let p = self.palette;
        let rows = &self.parts.connectors.rows;
        let list = if rows.is_empty() {
            quiet("No connectors yet.", p)
        } else {
            boxed(
                rows.iter()
                    .map(|row| line(Some("plug"), row.label.clone(), state(row), p)),
                p,
            )
        };
        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(quiet("Services your bots can use.", p))
            .child(list)
    }

    pub(crate) fn connectors_section(
        &self,
        panel: &PersonaPanelData,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = self.palette;
        let picks = &panel.persona.mcp;
        let pick = |pick: &ConnectorPick| {
            let account = pick.account.clone().unwrap_or_default();
            line(Some("plug"), named(&pick.server), account, p)
        };
        let manage =
            link("manage-connectors", "Manage", p).on_click(cx.listener(|desk, _, _, cx| {
                desk.show_settings(&PAGE, cx);
            }));
        let list = if picks.is_empty() {
            quiet("None yet.", p)
        } else {
            boxed(picks.iter().map(pick), p)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_reads_as_a_name() {
        assert_eq!(named("linear"), "Linear");
        assert_eq!(named(""), "");
    }
}
