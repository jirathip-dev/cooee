use cooee_ffi::models::{BotAccount, BotConnector, BotTool, PickChange};
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, px,
};

use super::pages::{Bot, Page};
use super::sheet::{ConnectorSheet, row, scrolled, sign_in_button, words, wrong};
use crate::app::Desk;
use crate::shared::card::{boxed, caption, link, quiet};
use crate::shared::icons::icon;
use crate::shared::style::switch;
use crate::shared::theme::Palette;

fn toggle(
    id: String,
    on: bool,
    change: impl Fn(bool) -> PickChange + 'static,
    p: Palette,
    cx: &mut Context<Desk>,
) -> Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .cursor_pointer()
        .aria_label(if on { "Turn off" } else { "Turn on" })
        .child(switch(on, p))
        .on_click(cx.listener(move |desk, _, _, cx| desk.change_picks(change(!on), cx)))
}

fn uses(c: &BotConnector, p: Palette, cx: &mut Context<Desk>) -> Stateful<Div> {
    let connector = c.name.clone();
    let change = move |on| PickChange::Use {
        connector: connector.clone(),
        on,
    };
    toggle(format!("use-{}", c.name), c.on, change, p, cx)
}

impl Bot {
    fn wrong(&self, at: &str, p: Palette) -> Option<Div> {
        let mine = self.picks.problem.as_ref().filter(|(c, _)| c == at);
        mine.map(|(_, why)| wrong(why.clone(), p))
    }
}

impl ConnectorSheet {
    pub(super) fn bot_list(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let Some(bot) = &self.pages.bot else {
            return div();
        };
        let rows = desk.parts.connectors.of_bot(&bot.picks.now);
        let add = link("add-connector", "+ Add", p).on_click(cx.listener(|desk, _, _, cx| {
            desk.open_connector_page(Page::Add(String::new()), cx);
        }));
        let top = div()
            .flex()
            .flex_none()
            .justify_between()
            .mt(px(4.))
            .mb(px(9.))
            .text_size(px(13.))
            .line_height(px(18.))
            .child(quiet(format!("Services {} may use.", bot.name), p).px_0())
            .child(add.px(px(4.)));
        let list = if !rows.is_empty() {
            boxed(rows.iter().map(|c| Self::bot_row(bot, c, p, cx)), p)
        } else if desk.parts.connectors.known() {
            quiet("No connectors yet.", p)
        } else {
            div()
        };
        div()
            .child(desk.sheet_title("Connectors", cx))
            .child(top)
            .child(scrolled([list.into_any_element()]))
    }

    fn bot_row(bot: &Bot, c: &BotConnector, p: Palette, cx: &mut Context<Desk>) -> Div {
        let name = c.name.clone();
        let says = (c.label.clone(), c.about.clone());
        let open = words(format!("choose-{name}"), Some("plug"), says, p)
            .cursor_pointer()
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.open_connector_page(Page::Choose(name.clone()), cx);
            }));
        let act = match &c.sign_in {
            Some(account) => sign_in_button(&c.name, account.clone(), p, cx),
            None => uses(c, p, cx),
        };
        let why = bot.wrong(&c.name, p);
        div()
            .child(row(open, act))
            .children(why.map(|w| w.px(px(13.)).pb(px(10.))))
    }

    pub(super) fn choose(&self, name: &str, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let Some(bot) = &self.pages.bot else {
            return div();
        };
        let rows = desk.parts.connectors.of_bot(&bot.picks.now);
        let title = desk.parts.connectors.label(name);
        let mut parts: Vec<AnyElement> = Vec::new();
        if let Some(c) = rows.iter().find(|c| c.name == name) {
            let may = (format!("{} may use it", bot.name), c.about.clone());
            let used = row(
                words("may-use".into(), Some("plug"), may, p),
                uses(c, p, cx),
            );
            parts.push(boxed([used], p).mt(px(9.)).into_any_element());
            if !c.accounts.is_empty() && (c.on || c.sign_in.is_some()) {
                parts.push(caption("Account", p).mt(px(14.)).into_any_element());
                let rows = c.accounts.iter().map(|a| account_row(c, a, p, cx));
                parts.push(boxed(rows, p).into_any_element());
            } else if let Some(account) = &c.sign_in {
                let out = words(
                    "no-account".into(),
                    None,
                    ("Signed out".into(), String::new()),
                    p,
                );
                let act = sign_in_button(name, account.clone(), p, cx);
                parts.push(boxed([row(out, act)], p).mt(px(9.)).into_any_element());
            }
            if c.on && desk.parts.connectors.known() {
                parts.push(caption("Tools", p).mt(px(14.)).into_any_element());
                parts.push(tools(c, p, cx).into_any_element());
            }
        }
        let bottom = div().mt(px(18.)).flex().flex_none().justify_end();
        div()
            .child(desk.sheet_title(title, cx))
            .children(bot.wrong(name, p).map(|w| w.mt(px(6.))))
            .child(scrolled(parts).into_any_element())
            .child(bottom.child(self.done(cx, p)))
    }
}

fn account_row(c: &BotConnector, a: &BotAccount, p: Palette, cx: &mut Context<Desk>) -> Div {
    let about = if a.signed_in { "" } else { "Signed out" };
    let says = (a.label.clone(), about.to_owned());
    let line = words(format!("account-{}", a.name), None, says, p);
    if !a.signed_in {
        return row(line, sign_in_button(&c.name, a.name.clone(), p, cx));
    }
    let (connector, account) = (c.name.clone(), a.name.clone());
    let line = line
        .cursor_pointer()
        .on_click(cx.listener(move |desk, _, _, cx| {
            let change = PickChange::Account {
                connector: connector.clone(),
                account: account.clone(),
            };
            desk.change_picks(change, cx);
        }));
    let tick = a.on.then(|| icon("check", 18., p.foreground));
    row(line, div().children(tick))
}

fn tools(c: &BotConnector, p: Palette, cx: &mut Context<Desk>) -> Div {
    if c.tools.is_empty() {
        return quiet("Every tool it offers. It asks you before each use.", p);
    }
    let one = |t: &BotTool| {
        let (connector, tool) = (c.name.clone(), t.name.clone());
        let change = move |on| PickChange::Tool {
            connector: connector.clone(),
            tool: tool.clone(),
            on,
        };
        let says = (t.label.clone(), t.about.clone());
        let line = words(format!("tool-words-{}", t.name), None, says, p);
        row(
            line,
            toggle(format!("tool-{}", t.name), t.on, change, p, cx),
        )
    };
    boxed(c.tools.iter().map(one).collect::<Vec<_>>(), p)
}
