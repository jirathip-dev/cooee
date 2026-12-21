//! Settings › Devices & Passkeys sections: pending pairing requests (with device passkey proof), paired devices,
//! and registered passkeys.

use cooee_ffi::models::{DeviceInfo, PairAskInfo};
use gpui::{
    Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};

use super::super::Desk;
use super::super::actions::approve::{prove_passkey, register_device_passkey};
use super::{pill, section};

impl Desk {
    pub(super) fn settings_devices(&self, cx: &mut Context<Self>) -> Div {
        let asks: Vec<_> = self
            .settings
            .pair_asks
            .iter()
            .enumerate()
            .map(|(i, a)| self.pair_ask_row(i, a, cx))
            .collect();
        let devices = self
            .settings
            .devices
            .iter()
            .enumerate()
            .map(|(i, d)| self.device_row(i, d, cx));
        section(self.palette, "Devices")
            .children(asks)
            .children(devices)
    }

    fn pair_ask_row(&self, i: usize, ask: &PairAskInfo, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let (id_yes, id_no) = (ask.id.clone(), ask.id.clone());
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(format!("{} · word {}", ask.label, ask.word))
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        pill("Approve", true, p)
                            .id(gpui::SharedString::from(format!("ask-yes-{i}")))
                            .on_click(cx.listener(move |desk, _, _, cx| {
                                let id = id_yes.clone();
                                desk.call(
                                    cx,
                                    async move |c| {
                                        let assertion = prove_passkey(c.clone()).await?;
                                        c.pair_answer(id, true, Some(assertion)).await
                                    },
                                    |desk, (), cx| desk.load_settings(cx),
                                );
                            })),
                    )
                    .child(
                        pill("Decline", false, p)
                            .id(gpui::SharedString::from(format!("ask-no-{i}")))
                            .on_click(cx.listener(move |desk, _, _, cx| {
                                let id = id_no.clone();
                                desk.call(
                                    cx,
                                    async move |c| c.pair_answer(id, false, None).await,
                                    |desk, (), cx| desk.load_settings(cx),
                                );
                            })),
                    ),
            )
    }

    fn device_row(&self, i: usize, device: &DeviceInfo, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let id = device.id.clone();
        let title = if device.me {
            format!("{} (this Mac)", device.label)
        } else {
            device.label.clone()
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(14.))
            .child(title)
            .children((!device.me).then(|| {
                pill("Remove", false, p)
                    .id(gpui::SharedString::from(format!("dev-rm-{i}")))
                    .on_click(cx.listener(move |desk, _, _, cx| {
                        let id = id.clone();
                        desk.call(
                            cx,
                            async move |c| c.remove_device(id).await,
                            |desk, (), cx| desk.load_settings(cx),
                        );
                    }))
            }))
    }

    pub(super) fn settings_passkeys(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let rows = self.settings.passkeys.iter().enumerate().map(|(i, k)| {
            let id = k.id.clone();
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(14.))
                .child(if k.mine {
                    format!("{} (this device)", k.label)
                } else {
                    k.label.clone()
                })
                .child(
                    pill("Remove", false, p)
                        .id(gpui::SharedString::from(format!("key-rm-{i}")))
                        .on_click(cx.listener(move |desk, _, _, cx| {
                            let id = id.clone();
                            desk.call(
                                cx,
                                async move |c| c.remove_passkey(id).await,
                                |desk, (), cx| desk.load_settings(cx),
                            );
                        })),
                )
        });
        section(p, "Passkeys").children(rows).child(
            pill("Register this Mac", true, p)
                .id("settings-reg-passkey")
                .on_click(cx.listener(|desk, _, _, cx| {
                    desk.call(cx, register_device_passkey, |desk, (), cx| {
                        desk.load_settings(cx);
                    });
                })),
        )
    }
}
