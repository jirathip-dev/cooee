use cooee_ffi::FfiError;
use cooee_ffi::client::CooeeClient;
use cooee_ffi::models::PairAskInfo;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use std::sync::Arc;

use crate::app::Desk;
use crate::features::devices::passkey::kept_key;
use crate::shared::card::{boxed, head, line, link, quiet, small};
use crate::shared::style::{color, touch_button};
use crate::shared::theme::Palette;

impl Desk {
    pub(super) fn load_devices(&self, cx: &mut Context<Self>) {
        let own = cx.background_executor().spawn(async { kept_key() });
        self.call(
            cx,
            async |c| {
                let paired = c.devices().await?;
                let asks = c.pair_asks().await?;
                Ok((paired, asks, c.passkeys().await?, own.await))
            },
            |desk, (paired, asks, keys, own), _| {
                let devices = &mut desk.parts.devices;
                devices.paired = paired;
                devices.asks = asks;
                devices.keys = keys;
                devices.read_own(own.map(|key| key.map(|k| k.id())));
            },
        );
    }

    fn device_button(
        &self,
        id: String,
        label: &'static str,
        strong: bool,
        cx: &mut Context<Self>,
        call: impl AsyncFnOnce(Arc<CooeeClient>) -> Result<(), FfiError> + Clone + 'static,
    ) -> Stateful<Div> {
        small(label, strong, self.palette)
            .id(SharedString::from(id))
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.call(cx, call.clone(), |desk, (), cx| desk.load_devices(cx));
            }))
    }

    pub(super) fn devices_page(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let devices = &self.parts.devices;
        let asks: Vec<_> = devices.asks.iter().map(|a| self.pair_ask(a, cx)).collect();
        let paired = devices.paired.iter().map(|d| {
            let about = if d.me { "This Mac" } else { "" };
            let id = d.id.clone();
            let remove = (!d.me).then(|| {
                let call = async move |c: Arc<CooeeClient>| c.remove_device(id).await;
                self.device_button(format!("device-{}", d.id), "Remove", false, cx, call)
            });
            line(None, d.label.clone(), about, p).children(remove)
        });
        let paired: Vec<_> = paired.collect();
        let keys = devices.keys.iter().map(|k| {
            let about = if devices.is_own(k) { "This Mac" } else { "" };
            let id = k.id.clone();
            let call = async move |c: Arc<CooeeClient>| c.remove_passkey(id).await;
            let remove = self.device_button(format!("key-{}", k.id), "Remove", false, cx, call);
            line(None, k.label.clone(), about, p).child(remove)
        });
        let keys: Vec<_> = keys.collect();
        let offer = devices.offers_passkey().then(|| self.passkey_offer(cx));
        let pair = link("pair-device", "+ Pair", p).on_click(cx.listener(|desk, _, _, cx| {
            desk.call(
                cx,
                async |c| c.open_pair_code().await,
                |desk, code, _| desk.parts.devices.code = Some(code),
            );
        }));
        let code = devices.code.as_ref();
        let code = code.map(|c| quiet(format!("Type {} on the new device.", c.code), p));
        let page = div().flex().flex_col().gap(px(9.));
        let page = if asks.is_empty() {
            page
        } else {
            page.child(head("Wants to connect", p))
                .child(boxed(asks, p))
        };
        let page = page.children(problem(devices.ask_problem.as_ref(), p));
        page.child(head("Paired", p).child(pair))
            .children(code)
            .child(boxed(paired, p))
            .child(head("Passkeys", p))
            .child(quiet("A passkey lets a device approve asks.", p))
            .child(boxed(offer.into_iter().chain(keys), p))
            .children(problem(devices.own_problem.as_ref(), p))
            .children(problem(devices.key_problem.as_ref(), p))
            .child(head("This Mac", p))
            .child(boxed([self.server_line(cx), self.update_line(cx)], p))
            .children(self.update_problem())
    }

    fn pair_ask(&self, ask: &PairAskInfo, cx: &mut Context<Self>) -> Div {
        let no = ask.id.clone();
        let decline = async move |c: Arc<CooeeClient>| c.pair_answer(no, false, None).await;
        let word = format!("Shows the word {}", ask.word);
        line(None, ask.label.clone(), word, self.palette)
            .child(self.device_button(format!("no-{}", ask.id), "Decline", false, cx, decline))
            .child(self.let_in_button(ask, cx))
    }

    fn let_in_button(&self, ask: &PairAskInfo, cx: &mut Context<Self>) -> Stateful<Div> {
        let (id, label) = (ask.id.clone(), ask.label.clone());
        small_touch("Approve", self.palette)
            .id(SharedString::from(format!("yes-{}", ask.id)))
            .aria_label("Approve with Touch ID")
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.let_in(id.clone(), &label, cx);
            }))
    }

    fn passkey_offer(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let make = small_touch("Make a passkey", p)
            .id("make-passkey")
            .aria_label("Make a passkey with Touch ID")
            .on_click(cx.listener(|desk, _, _, cx| desk.make_passkey(cx)));
        line(None, "This Mac", "Has no passkey yet", p).child(make)
    }

    fn server_line(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let url = self.link.as_ref().map(|l| l.client.server().url);
        let said = if self.offline {
            "Reconnecting…"
        } else {
            "Connected"
        };
        let leave = small("Disconnect", false, p)
            .id("disconnect")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.disconnect();
                cx.notify();
            }));
        line(None, url.unwrap_or_default(), said, p).child(leave)
    }
}

fn small_touch(label: &'static str, p: Palette) -> Div {
    touch_button(label, true, p)
        .h(px(30.))
        .px(px(13.))
        .text_size(px(13.))
}

fn problem(why: Option<&String>, p: Palette) -> Option<Div> {
    why.map(|why| quiet(why.clone(), p).text_color(color(p.red)))
}
