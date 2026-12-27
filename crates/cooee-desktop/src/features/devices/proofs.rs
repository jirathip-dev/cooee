use gpui::Context;

use crate::app::Desk;
use crate::features::devices::passkey::{kept_key, let_in, make, new_key, touch_id};

impl Desk {
    pub(super) fn let_in(&mut self, id: String, label: &str, cx: &mut Context<Self>) {
        if !self.parts.devices.prove() {
            return;
        }
        let background = cx.background_executor().clone();
        let reason = format!("let “{label}” use this cooee");
        self.call_proven(
            cx,
            async move |c| {
                let key = async || background.spawn(async { kept_key() }).await;
                let_in(&c, id, key, async || touch_id(reason).await).await
            },
            |desk, sent, cx| {
                let devices = &mut desk.parts.devices;
                devices.proving = false;
                devices.ask_problem = sent.err().map(|why| why.to_string());
                desk.load_devices(cx);
            },
        );
        cx.notify();
    }

    pub(super) fn make_passkey(&mut self, cx: &mut Context<Self>) {
        if !self.parts.devices.prove() {
            return;
        }
        let background = cx.background_executor().clone();
        self.call_proven(
            cx,
            async move |c| {
                let key = async || background.spawn(async { new_key() }).await;
                let reason = "make this Mac’s passkey".to_owned();
                make(&c, key, async || touch_id(reason).await).await
            },
            |desk, made, cx| {
                if made.is_ok() {
                    desk.chat.answers.passkey_made();
                }
                let devices = &mut desk.parts.devices;
                devices.proving = false;
                devices.key_problem = made.err();
                desk.load_devices(cx);
            },
        );
        cx.notify();
    }
}
