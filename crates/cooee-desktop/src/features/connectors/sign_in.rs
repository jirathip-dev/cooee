use gpui::{
    App, ClickEvent, ClipboardItem, Context, Div, InteractiveElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::pages::{Client, Page};
use super::sheet::{ConnectorSheet, wrong};
use super::signing::{SignIn, Step};
use crate::app::Desk;
use crate::shared::card::{boxed, caption, line, quiet, small, typing};
use crate::shared::style::button;
use crate::shared::theme::Palette;
use crate::shared::typing::dots;

fn cancel(p: Palette, cx: &mut Context<Desk>) -> impl gpui::IntoElement + use<> {
    button("Cancel", false, p)
        .id("connector-cancel")
        .on_click(cx.listener(|desk, _, _, cx| {
            desk.dismiss_sheet();
            cx.notify();
        }))
}

fn own_client(
    connector: &str,
    desk: &Desk,
    cx: &mut Context<Desk>,
) -> Option<impl gpui::IntoElement + use<>> {
    let found = desk.parts.connectors.info(connector);
    let connector = found.filter(|c| c.auth == "oauth")?.name.clone();
    let own = button("Use your own client", false, desk.palette)
        .id("connector-client")
        .on_click(cx.listener(move |desk, _, _, cx| {
            let typed = Client {
                connector: connector.clone(),
                ..Client::default()
            };
            desk.open_connector_page(Page::Client(typed), cx);
        }));
    Some(own)
}

fn type_in(
    on_secret: bool,
    cx: &mut Context<Desk>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |desk, _, _, cx| {
        desk.in_pages(cx, |pages| {
            if let Some(Page::Client(c)) = pages.top_mut() {
                c.on_secret = on_secret;
            }
        });
    })
}

impl ConnectorSheet {
    pub(super) fn signing(open: &SignIn, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let label = desk.parts.connectors.label(&open.connector);
        let problem = open.problem.clone().map(|why| wrong(why, p).mt(px(10.)));
        let page = div().child(desk.sheet_title(format!("Sign in to {label}"), cx));
        let says = |text: &str| div().mt(px(6.)).child(text.to_owned());
        let buttons = div()
            .mt(px(18.))
            .flex()
            .flex_none()
            .justify_end()
            .gap(px(10.));
        match &open.step {
            Step::Starting => page
                .child(says("Getting the sign-in page…"))
                .child(buttons.child(cancel(p, cx))),
            Step::Browser { open, .. } => {
                let link = open.clone();
                let again = button("Open page again", false, p)
                    .id("connector-open")
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&link)));
                let text = "Finish in your browser. This closes by itself when you’re done.";
                page.child(says(text))
                    .children(problem)
                    .child(buttons.child(again).child(cancel(p, cx)))
            }
            Step::Token { help, typed, .. } => {
                let help = (!help.is_empty()).then(|| says(help));
                let save = if open.saving() { "Saving…" } else { "Save" };
                let ready = !open.saving() && !typed.trim().is_empty();
                page.children(help)
                    .child(typing(&dots(typed), "Paste the token", true, p).mt(px(12.)))
                    .children(problem)
                    .child(desk.sheet_buttons(save, ready, cx))
            }
            Step::Failed => {
                let again = button("Try again", true, p)
                    .id("connector-again")
                    .on_click(cx.listener(|desk, _, _, cx| desk.sign_in_again(cx)));
                page.children(problem).child(
                    buttons
                        .children(own_client(&open.connector, desk, cx))
                        .child(cancel(p, cx))
                        .child(again),
                )
            }
        }
    }

    pub(super) fn new_account(
        &self,
        connector: &str,
        name: &str,
        desk: &Desk,
        cx: &mut Context<Desk>,
    ) -> Div {
        let p = desk.palette;
        let label = desk.parts.connectors.label(connector);
        let wrong = self.wrong("", p);
        let own = wrong.as_ref().and_then(|_| own_client(connector, desk, cx));
        div()
            .child(desk.sheet_title(format!("Another {label} account"), cx))
            .child(caption("Name", p).mt(px(12.)))
            .child(typing(name, "Work", true, p))
            .children(wrong)
            .children(own.map(|own| div().mt(px(10.)).flex().child(own)))
            .child(desk.sheet_buttons("Sign in", !name.trim().is_empty(), cx))
    }

    pub(super) fn client(&self, typed: &Client, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let id = typing(&typed.id, "Client ID", !typed.on_secret, p)
            .id("client-id")
            .on_click(type_in(false, cx));
        let hidden = dots(&typed.secret);
        let secret = typing(&hidden, "Client secret, if it has one", typed.on_secret, p)
            .id("client-secret")
            .on_click(type_in(true, cx));
        let back = desk.link.as_ref().map(|l| l.client.connector_callback());
        let back = back.map(|url| {
            let copied = url.clone();
            let copy = small("Copy", false, p)
                .id("copy-callback")
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                });
            boxed([line(None, "Redirect address", url, p).child(copy)], p).mt(px(12.))
        });
        let label = desk.parts.connectors.label(&typed.connector);
        let about = format!("Make a client for Cooee at {label} with this redirect address.");
        let save = if self.pages.busy { "Saving…" } else { "Save" };
        let ready = !self.pages.busy && !typed.id.trim().is_empty();
        div()
            .child(desk.sheet_title("Your own sign-in client", cx))
            .child(quiet(about, p).px_0().mt(px(4.)))
            .children(back)
            .child(id.mt(px(12.)))
            .child(secret.mt(px(9.)))
            .children(self.wrong("", p))
            .child(desk.sheet_buttons(save, ready, cx))
    }
}
