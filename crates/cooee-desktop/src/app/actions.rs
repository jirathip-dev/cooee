use cooee_ffi::models::Server;
use gpui::Context;

use crate::app::Desk;
use crate::app::parts::Parts;
use crate::features::chat::pane::ChatPane;
use crate::features::groups::Groups;
use crate::features::home::pane::HomePane;
use crate::shared::link::Link;

impl Desk {
    pub(crate) fn open_link(&mut self, saved: Server, cx: &mut Context<Self>) {
        self.forget_server();
        match Link::new(saved) {
            Ok(mut link) => {
                if let Err(e) = link.watch_home() {
                    self.error = Some(e.to_string());
                }
                if self.notifications.on()
                    && let Err(e) = link.watch_alerts()
                {
                    self.error = Some(e.to_string());
                }
                self.link = Some(link);
                self.reload_home(cx);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    pub(crate) fn disconnect(&mut self) {
        self.forget_server();
        self.error = None;
    }

    fn forget_server(&mut self) {
        self.reset_search();
        if let Some(mut link) = self.link.take() {
            link.stop();
        }
        self.guard.reset();
        self.notifications.leave();
        self.home = HomePane::default();
        self.portrait = crate::app::portrait::Portrait::default();
        self.birds.reset_header();
        self.chat = ChatPane::default();
        self.groups = Groups::default();
        self.parts = Parts::default();
        self.sheet = None;
        self.files.open = None;
        self.settings.open = false;
    }

    pub(crate) fn call<T: 'static>(
        &self,
        cx: &mut Context<Self>,
        call: impl AsyncFnOnce(
            std::sync::Arc<cooee_ffi::client::CooeeClient>,
        ) -> Result<T, cooee_ffi::FfiError>
        + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        self.call_handled(cx, call, then, |desk, e, _| {
            desk.error = Some(e.to_string());
        });
    }

    pub(crate) fn call_handled<T: 'static>(
        &self,
        cx: &mut Context<Self>,
        call: impl AsyncFnOnce(
            std::sync::Arc<cooee_ffi::client::CooeeClient>,
        ) -> Result<T, cooee_ffi::FfiError>
        + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        on_err: impl FnOnce(&mut Self, cooee_ffi::FfiError, &mut Context<Self>) + 'static,
    ) {
        let Some(client) = self.link.as_ref().map(|l| l.client.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let answer = call(client.clone()).await;
            this.update(cx, |desk, cx| {
                let now = desk.link.as_ref();
                if !now.is_some_and(|l| std::sync::Arc::ptr_eq(&l.client, &client)) {
                    return;
                }
                match answer {
                    Ok(v) => then(desk, v, cx),
                    Err(e) => on_err(desk, e, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn call_proven<T: 'static>(
        &self,
        cx: &mut Context<Self>,
        call: impl AsyncFnOnce(std::sync::Arc<cooee_ffi::client::CooeeClient>) -> T + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let Some(link) = self.link.as_ref() else {
            return;
        };
        let answer = link.while_open(call(link.client.clone()));
        cx.spawn(async move |this, cx| {
            let Some(answer) = answer.await else {
                return;
            };
            this.update(cx, |desk, cx| {
                then(desk, answer, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
