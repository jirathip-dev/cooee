use std::sync::Arc;
use std::time::Duration;

use cooee_ffi::FfiError;
use cooee_ffi::client::CooeeClient;
use cooee_ffi::models::{ConnectorPick, PickChange};
use gpui::Context;

use super::pages::{Page, Pages};
use super::sheet::ConnectorSheet;
use super::signing::{Next, SignIn, Step};
use crate::app::Desk;

const ASK_AGAIN: Duration = Duration::from_secs(1);

impl Desk {
    pub(super) fn load_connectors(&self, cx: &mut Context<Self>) {
        self.call(
            cx,
            async |c| c.connectors().await,
            |desk, data, _| desk.parts.connectors.keep(Some(data)),
        );
    }

    pub(super) fn pages(&mut self) -> Option<&mut Pages> {
        self.sheet::<ConnectorSheet>().map(|s| &mut s.pages)
    }

    pub(super) fn in_pages(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Pages)) {
        if let Some(pages) = self.pages() {
            act(pages);
        }
        cx.notify();
    }

    pub(super) fn open_connector_page(&mut self, page: Page, cx: &mut Context<Self>) {
        match self.pages() {
            Some(pages) => pages.open(page),
            None => self.open_sheet(ConnectorSheet::new(Pages::new(None, vec![page]))),
        }
        cx.notify();
    }

    fn connector_call<T: 'static>(
        &mut self,
        at: String,
        cx: &mut Context<Self>,
        call: impl AsyncFnOnce(Arc<CooeeClient>) -> Result<T, FfiError> + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        if !self.pages().is_some_and(Pages::begin) {
            return;
        }
        self.call_handled(
            cx,
            async move |c| {
                let done = call(c.clone()).await?;
                Ok((done, c.connectors().await.ok()))
            },
            move |desk, (done, data), cx| {
                if data.is_none() {
                    desk.load_connectors(cx);
                }
                desk.parts.connectors.keep(data);
                if let Some(pages) = desk.pages() {
                    pages.busy = false;
                }
                then(desk, done, cx);
            },
            move |desk, e, _| {
                if let Some(pages) = desk.pages() {
                    pages.failed(&at, e.to_string());
                }
            },
        );
        cx.notify();
    }

    pub(super) fn add_connector(&mut self, catalogue: String, cx: &mut Context<Self>) {
        self.connector_call(
            catalogue.clone(),
            cx,
            async move |c| c.add_connector(catalogue).await,
            Self::show_added,
        );
    }

    pub(super) fn add_connector_address(&mut self, address: &str, cx: &mut Context<Self>) {
        let url = address.trim().to_owned();
        if url.is_empty() {
            return;
        }
        self.connector_call(
            String::new(),
            cx,
            async move |c| c.add_connector_url(url, None).await,
            Self::show_added,
        );
    }

    fn show_added(&mut self, name: String, cx: &mut Context<Self>) {
        self.in_pages(cx, |pages| pages.swap(Page::Connector(name)));
    }

    pub(super) fn remove_connector(&mut self, name: String, cx: &mut Context<Self>) {
        let gone = name.clone();
        self.connector_call(
            String::new(),
            cx,
            async move |c| c.remove_connector(name).await,
            move |desk, (), cx| {
                desk.parts.connectors.forget(&gone);
                desk.load_panel(cx);
                if !desk.pages().is_some_and(|pages| pages.forget(&gone)) {
                    desk.finish_sheet::<ConnectorSheet>();
                }
            },
        );
    }

    pub(super) fn sign_out_connector(
        &mut self,
        name: String,
        account: String,
        cx: &mut Context<Self>,
    ) {
        self.connector_call(
            String::new(),
            cx,
            async move |c| c.connector_signout(name, account).await,
            |desk, (), _| desk.leave_connector_page(),
        );
    }

    pub(super) fn save_connector_client(&mut self, cx: &mut Context<Self>) {
        let Some(Page::Client(typed)) = self.pages().and_then(|p| p.top()) else {
            return;
        };
        let (id, secret) = (typed.id.trim().to_owned(), typed.secret.trim().to_owned());
        if id.is_empty() {
            return;
        }
        let name = typed.connector.clone();
        let secret = (!secret.is_empty()).then_some(secret);
        self.connector_call(
            String::new(),
            cx,
            async move |c| c.connector_client(name, id, secret).await,
            |desk, (), cx| {
                desk.leave_connector_page();
                if matches!(
                    desk.pages().and_then(|p| p.top()),
                    Some(Page::Account { .. })
                ) {
                    desk.sign_in_new_account(cx);
                } else {
                    desk.sign_in_again(cx);
                }
            },
        );
    }

    fn leave_connector_page(&mut self) {
        if !self.pages().is_some_and(Pages::back) {
            self.finish_sheet::<ConnectorSheet>();
        }
    }

    fn connector_signed_in(&mut self) {
        if !self.pages().is_some_and(Pages::signed_in) {
            self.finish_sheet::<ConnectorSheet>();
        }
    }

    pub(super) fn sign_in_connector(
        &mut self,
        connector: String,
        account: String,
        cx: &mut Context<Self>,
    ) {
        let turn = self.parts.connectors.turn();
        let page = Page::SignIn(SignIn::new(connector, account, turn));
        self.open_connector_page(page, cx);
        self.start_connector(turn, cx);
    }

    pub(super) fn sign_in_new_account(&mut self, cx: &mut Context<Self>) {
        let Some(Page::Account { connector, name }) = self.pages().and_then(|p| p.top()) else {
            return;
        };
        let (connector, account) = (connector.clone(), name.trim().to_owned());
        if !account.is_empty() {
            self.sign_in_connector(connector, account, cx);
        }
    }

    pub(super) fn sign_in_again(&mut self, cx: &mut Context<Self>) {
        let turn = self.parts.connectors.turn();
        if let Some(open) = self.pages().and_then(Pages::signing) {
            open.again(turn);
            self.start_connector(turn, cx);
        }
        cx.notify();
    }

    fn connector_sign_in(&mut self, turn: u64) -> Option<&mut SignIn> {
        self.pages()?.sign_in(turn)
    }

    fn start_connector(&mut self, turn: u64, cx: &mut Context<Self>) {
        let Some(open) = self.connector_sign_in(turn) else {
            return;
        };
        let (connector, account) = (open.connector.clone(), open.account.clone());
        self.call(
            cx,
            async move |c| Ok(c.connector_signin(connector, account).await),
            move |desk, answer, cx| {
                let answer = answer.map_err(|e| e.to_string());
                let page = desk.pages().and_then(|pages| pages.started(turn, answer));
                if let Some(page) = page {
                    cx.open_url(&page);
                    desk.follow_connector(turn, cx);
                }
            },
        );
    }

    fn follow_connector(&mut self, turn: u64, cx: &mut Context<Self>) {
        let Some(Step::Browser { flow, .. }) = self.connector_sign_in(turn).map(|s| s.step.clone())
        else {
            return;
        };
        let wait = cx.background_executor().timer(ASK_AGAIN);
        self.call(
            cx,
            async move |c| {
                wait.await;
                let answer = c.connector_flow(flow).await;
                let done = answer.as_ref().is_ok_and(|f| f.state == "signed_in");
                let data = if done {
                    c.connectors().await.ok()
                } else {
                    None
                };
                Ok((answer, data))
            },
            move |desk, (answer, data), cx| {
                let Some(open) = desk.connector_sign_in(turn) else {
                    return;
                };
                match open.heard(answer) {
                    Next::Wait => desk.follow_connector(turn, cx),
                    Next::Stop => cx.activate(true),
                    Next::Done => {
                        desk.parts.connectors.keep(data);
                        desk.connector_signed_in();
                        cx.activate(true);
                    }
                }
            },
        );
    }

    pub(super) fn send_connector_token(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.pages().and_then(Pages::signing) else {
            return;
        };
        let Some((flow, token)) = open.send() else {
            return;
        };
        let turn = open.turn();
        let (connector, account) = (open.connector.clone(), open.account.clone());
        self.call_handled(
            cx,
            async move |c| {
                let flow = match flow {
                    Some(flow) => flow,
                    None => c.connector_signin(connector.clone(), account).await?.flow,
                };
                c.connector_token(connector, flow, token).await?;
                Ok(c.connectors().await.ok())
            },
            move |desk, data, _| {
                desk.parts.connectors.keep(data);
                if desk.connector_sign_in(turn).is_some() {
                    desk.connector_signed_in();
                }
            },
            move |desk, e, _| {
                if let Some(open) = desk.connector_sign_in(turn) {
                    open.refused(e.to_string());
                }
            },
        );
        cx.notify();
    }

    pub(super) fn change_picks(&mut self, change: PickChange, cx: &mut Context<Self>) {
        let mut connectors = std::mem::take(&mut self.parts.connectors);
        let bot = self.pages().and_then(|pages| pages.bot.as_mut());
        let send = bot.and_then(|bot| connectors.change(bot, change));
        self.parts.connectors = connectors;
        if let Some((bot, picks)) = send {
            self.save_picks(bot, picks, cx);
        }
        cx.notify();
    }

    fn save_picks(&self, bot: String, picks: Vec<ConnectorPick>, cx: &mut Context<Self>) {
        let again = bot.clone();
        self.change_bot(
            bot,
            cx,
            async move |c, bot| c.set_persona_connectors(bot, picks).await,
            move |desk, answer, cx| {
                if let Ok(saved) = &answer {
                    desk.parts.panel.saved(saved);
                }
                let bot = desk.pages().and_then(|pages| pages.bot.as_mut());
                let answer = answer.map(|bot| bot.mcp).map_err(|e| e.to_string());
                if let Some(next) = bot.and_then(|bot| bot.picks.finish(answer)) {
                    desk.save_picks(again, next, cx);
                }
            },
        );
    }
}
