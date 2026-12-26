use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, px,
};

use super::pages::{Page, Pages};
use crate::app::Desk;
use crate::app::sheet::Sheet;
use crate::shared::card::{line, quiet, small};
use crate::shared::style::{button, color};
use crate::shared::theme::Palette;

pub(super) struct ConnectorSheet {
    pub(super) pages: Pages,
}

impl ConnectorSheet {
    pub(super) const fn new(pages: Pages) -> Self {
        Self { pages }
    }
}

impl Sheet for ConnectorSheet {
    fn width(&self) -> f32 {
        480.
    }

    fn text(&mut self) -> Option<&mut String> {
        self.pages.text()
    }

    fn next(&mut self) {
        self.pages.next();
    }

    fn back(&mut self) -> bool {
        self.pages.back()
    }

    fn busy(&self) -> bool {
        let saving = self.pages.bot.as_ref().is_some_and(|b| b.picks.saving());
        let token = matches!(self.pages.top(), Some(Page::SignIn(s)) if s.saving());
        self.pages.busy || saving || token
    }

    fn submit(&self) -> fn(&mut Desk, &mut Context<Desk>) {
        Desk::submit_connectors
    }

    fn view(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        match self.pages.top() {
            Some(Page::Bot) => self.bot_list(desk, cx),
            Some(Page::Choose(name)) => self.choose(name, desk, cx),
            Some(Page::Add(address)) => self.add(address, desk, cx),
            Some(Page::Connector(name)) => self.detail(name, desk, cx),
            Some(Page::Account { connector, name }) => self.new_account(connector, name, desk, cx),
            Some(Page::SignIn(open)) => Self::signing(open, desk, cx),
            Some(Page::Client(typed)) => self.client(typed, desk, cx),
            Some(Page::SignOut { connector, account }) => {
                self.sign_out(connector, account, desk, cx)
            }
            Some(Page::Remove(name)) => self.remove(name, desk, cx),
            None => div(),
        }
    }
}

impl ConnectorSheet {
    pub(super) fn wrong(&self, at: &str, p: Palette) -> Option<Div> {
        self.pages.why(at).map(|why| wrong(why, p).mt(px(10.)))
    }

    pub(super) fn done(&self, cx: &mut Context<Desk>, p: Palette) -> Stateful<Div> {
        let label = if self.pages.first() { "Done" } else { "Back" };
        button(label, false, p)
            .id("connectors-done")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.dismiss_sheet();
                cx.notify();
            }))
    }
}

pub(super) fn wrong(why: String, p: Palette) -> Div {
    quiet(why, p).px_0().text_color(color(p.red))
}

pub(super) fn scrolled(parts: impl IntoIterator<Item = AnyElement>) -> AnyElement {
    div()
        .id("connector-page")
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .children(parts)
        .into_any_element()
}

pub(super) fn words(
    id: String,
    glyph: Option<&'static str>,
    (label, about): (String, String),
    p: Palette,
) -> Stateful<Div> {
    line(glyph, label, about, p)
        .id(SharedString::from(id))
        .flex_1()
        .min_w_0()
        .pr_0()
}

pub(super) fn row(words: Stateful<Div>, act: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .pr(px(13.))
        .child(words)
        .child(act)
}

pub(super) fn sign_in_button(
    connector: &str,
    account: String,
    p: Palette,
    cx: &mut Context<Desk>,
) -> Stateful<Div> {
    let name = connector.to_owned();
    small("Sign in", false, p)
        .id(SharedString::from(format!("sign-in-{connector}-{account}")))
        .on_click(cx.listener(move |desk, _, _, cx| {
            desk.sign_in_connector(name.clone(), account.clone(), cx);
        }))
}

impl Desk {
    fn submit_connectors(&mut self, cx: &mut Context<Self>) {
        match self.pages().and_then(|p| p.top()) {
            Some(Page::Add(address)) => {
                let address = address.clone();
                self.add_connector_address(&address, cx);
            }
            Some(Page::Account { .. }) => self.sign_in_new_account(cx),
            Some(Page::SignIn(_)) => self.send_connector_token(cx),
            Some(Page::Client(_)) => self.save_connector_client(cx),
            Some(Page::SignOut { connector, account }) => {
                let (connector, account) = (connector.clone(), account.clone());
                self.sign_out_connector(connector, account, cx);
            }
            Some(Page::Remove(name)) => {
                let name = name.clone();
                self.remove_connector(name, cx);
            }
            Some(Page::Bot | Page::Choose(_) | Page::Connector(_)) | None => {}
        }
    }
}
