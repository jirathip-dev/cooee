use cooee_ffi::models::{
    ConnectorAccountInfo, ConnectorInfo, connector_account_label, connector_from,
    connector_sign_out_says,
};
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

use super::pages::{Client, Page};
use super::sheet::{ConnectorSheet, row, scrolled, sign_in_button, words};
use crate::app::Desk;
use crate::shared::card::{boxed, caption, head, link, quiet, small};
use crate::shared::icons::icon;
use crate::shared::style::{button, color};
use crate::shared::theme::Palette;

fn told(label: &'static str, text: String, p: Palette) -> Div {
    div()
        .px(px(13.))
        .py(px(10.))
        .child(quiet(label, p).px_0())
        .child(text)
}

fn tools(c: &ConnectorInfo, p: Palette) -> Div {
    let t = &c.tools;
    let kinds = [
        ("Reads by itself", &t.read),
        ("Asks you first", &t.write),
        ("Never used", &t.never),
    ];
    let named = |tools: &[String]| {
        let names: Vec<String> = tools.iter().map(|t| connector_account_label(t)).collect();
        names.join(", ")
    };
    let kinds = kinds.into_iter().filter(|(_, tools)| !tools.is_empty());
    let kinds: Vec<Div> = kinds
        .map(|(label, tools)| told(label, named(tools), p))
        .collect();
    if kinds.is_empty() {
        return quiet("It asks you before each tool it uses.", p).px_0();
    }
    boxed(kinds, p)
}

fn account(c: &ConnectorInfo, a: &ConnectorAccountInfo, p: Palette, cx: &mut Context<Desk>) -> Div {
    let ready = a.state == "signed_in";
    let about = match &a.why {
        _ if ready => "Signed in".to_owned(),
        Some(why) if !why.is_empty() => format!("Signed out · {why}"),
        _ => "Signed out".to_owned(),
    };
    let says = (connector_account_label(&a.name), about);
    let line = words(format!("own-{}", a.name), None, says, p);
    let act = if ready {
        let (connector, account) = (c.name.clone(), a.name.clone());
        small("Sign out", false, p)
            .id(SharedString::from(format!("sign-out-{}", a.name)))
            .on_click(cx.listener(move |desk, _, _, cx| {
                let page = Page::SignOut {
                    connector: connector.clone(),
                    account: account.clone(),
                };
                desk.open_connector_page(page, cx);
            }))
    } else {
        sign_in_button(&c.name, a.name.clone(), p, cx)
    };
    row(line, act)
}

fn accounts(c: &ConnectorInfo, p: Palette, cx: &mut Context<Desk>) -> Vec<AnyElement> {
    let name = c.name.clone();
    let add =
        link("add-account", "+ Add account", p).on_click(cx.listener(move |desk, _, _, cx| {
            let page = Page::Account {
                connector: name.clone(),
                name: String::new(),
            };
            desk.open_connector_page(page, cx);
        }));
    let list = if c.accounts.is_empty() {
        let line = words(
            "own-none".into(),
            None,
            ("Signed out".into(), String::new()),
            p,
        );
        vec![row(line, sign_in_button(&c.name, "default".into(), p, cx))]
    } else {
        c.accounts.iter().map(|a| account(c, a, p, cx)).collect()
    };
    let more = (!c.accounts.is_empty()).then_some(add);
    let own = (c.auth == "oauth").then(|| own_client(c.name.clone(), p, cx));
    [
        head("Accounts", p)
            .px_0()
            .mt(px(6.))
            .mb(px(5.))
            .children(more)
            .into_any_element(),
        boxed(list, p).into_any_element(),
    ]
    .into_iter()
    .chain(own)
    .collect()
}

fn own_client(connector: String, p: Palette, cx: &mut Context<Desk>) -> AnyElement {
    let about = "Only for a service that asks for one";
    let line = words(
        "own-client".into(),
        None,
        ("Your own sign-in client".into(), about.into()),
        p,
    )
    .cursor_pointer()
    .on_click(cx.listener(move |desk, _, _, cx| {
        let typed = Client {
            connector: connector.clone(),
            ..Client::default()
        };
        desk.open_connector_page(Page::Client(typed), cx);
    }));
    let line = row(line, icon("right", 16., p.mute));
    boxed([line], p).mt(px(9.)).into_any_element()
}

impl ConnectorSheet {
    pub(super) fn detail(&self, name: &str, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let shown = desk.parts.connectors.info(name);
        let mut parts: Vec<AnyElement> = Vec::new();
        if let Some(c) = shown {
            if c.auth != "none" {
                parts.extend(accounts(c, p, cx));
            }
            if !c.leaves.is_empty() {
                parts.push(
                    caption("What leaves your Mini", p)
                        .mt(px(14.))
                        .into_any_element(),
                );
                parts.push(
                    quiet(c.leaves.clone(), p)
                        .px_0()
                        .text_color(color(p.foreground))
                        .into_any_element(),
                );
            }
            parts.push(caption("Tools", p).mt(px(14.)).into_any_element());
            parts.push(tools(c, p).into_any_element());
        }
        let gone = name.to_owned();
        let remove = button("Remove", false, p)
            .text_color(color(p.red))
            .id("connector-remove")
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.open_connector_page(Page::Remove(gone.clone()), cx);
            }));
        let from = shown.map(|c| quiet(connector_from(c), p).px_0().mb(px(6.)));
        let bottom = div().mt(px(18.)).flex().flex_none().justify_between();
        div()
            .child(desk.sheet_title(desk.parts.connectors.label(name), cx))
            .children(from)
            .child(scrolled(parts))
            .child(bottom.child(remove).child(self.done(cx, p)))
    }

    pub(super) fn sign_out(
        &self,
        connector: &str,
        account: &str,
        desk: &Desk,
        cx: &mut Context<Desk>,
    ) -> Div {
        let info = desk.parts.connectors.info(connector);
        let says = info.map(|c| connector_sign_out_says(c, account));
        let title = format!("Sign out of {}?", desk.parts.connectors.label(connector));
        self.asking(
            title,
            says.unwrap_or_default(),
            ("Sign out", "Signing out…"),
            desk,
            cx,
        )
    }

    pub(super) fn remove(&self, name: &str, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let title = format!("Remove {}?", desk.parts.connectors.label(name));
        let says = "Its accounts are signed out, and no bot can use it any more.".to_owned();
        self.asking(title, says, ("Remove", "Removing…"), desk, cx)
    }

    fn asking(
        &self,
        title: String,
        says: String,
        (label, doing): (&'static str, &'static str),
        desk: &Desk,
        cx: &mut Context<Desk>,
    ) -> Div {
        let label = if self.pages.busy { doing } else { label };
        div()
            .child(desk.sheet_title(title, cx))
            .child(div().mt(px(6.)).child(says))
            .children(self.wrong("", desk.palette))
            .child(desk.sheet_buttons(label, !self.pages.busy, cx))
    }
}
