use cooee_ffi::models::{
    AccountState, DeviceInfo, PairAskInfo, PairCodeInfo, PasskeyInfo, SignInRow,
};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::app::Desk;
use crate::shared::style::{MONO, color};
use crate::shared::theme::Palette;

#[derive(Debug, Default)]
pub struct SettingsState {
    pub open: bool,
    pub loading: bool,
    pub signins: Vec<SignInRow>,
    pub devices: Vec<DeviceInfo>,
    pub pair_asks: Vec<PairAskInfo>,
    pub passkeys: Vec<PasskeyInfo>,
    pub pair_code: Option<PairCodeInfo>,
}

impl Desk {
    pub(crate) fn toggle_settings(&mut self, cx: &mut Context<Self>) {
        self.dismiss_search(cx);
        self.settings.open = !self.settings.open;
        if self.settings.open {
            self.load_settings(cx);
        }
        cx.notify();
    }

    pub(crate) fn load_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.loading = true;
        self.call(
            cx,
            async |c| {
                let signins = c.signins().await.unwrap_or_default();
                let devices = c.devices().await.unwrap_or_default();
                let asks = c.pair_asks().await.unwrap_or_default();
                let keys = c.passkeys().await.unwrap_or_default();
                Ok((signins, devices, asks, keys))
            },
            |desk, (signins, devices, asks, keys), _| {
                desk.settings.loading = false;
                desk.settings.signins = signins;
                desk.settings.devices = devices;
                desk.settings.pair_asks = asks;
                desk.settings.passkeys = keys;
            },
        );
    }

    pub(crate) fn settings_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let url = self
            .link
            .as_ref()
            .map_or_else(|| "Not connected".into(), |l| l.client.server().url);
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .pt(px(28.))
            .pb(px(16.))
            .child(
                div()
                    .text_size(px(26.))
                    .font_weight(FontWeight::BOLD)
                    .child("Settings"),
            )
            .child(
                pill("Done", false, p)
                    .id("settings-close")
                    .on_click(cx.listener(|desk, _, _, cx| {
                        desk.settings.open = false;
                        cx.notify();
                    })),
            );
        let body = div()
            .id("settings-scroll")
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(18.))
            .overflow_y_scroll()
            .child(self.settings_server(&url, cx))
            .child(self.settings_updates(cx))
            .child(self.settings_look(cx))
            .child(self.settings_signins(cx))
            .child(self.settings_devices(cx))
            .child(self.settings_passkeys(cx));
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .px(px(36.))
            .pb(px(24.))
            .child(header)
            .children(self.error_line())
            .child(body)
            .into_any_element()
    }

    fn settings_server(&self, url: &str, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let status = if self.offline {
            "Reconnecting…"
        } else {
            "Live"
        };
        section(p, "Server")
            .child(
                pill("Refresh chats", false, p)
                    .id("refresh-home")
                    .on_click(cx.listener(|desk, _, _, cx| desk.reload_home(cx))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(px(14.))
                            .child(url.to_owned()),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(color(p.mute))
                            .child(status),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(pill("Pair a device", true, p).id("settings-pair").on_click(
                        cx.listener(|desk, _, _, cx| {
                            desk.call(
                                cx,
                                async |c| c.open_pair_code().await,
                                |desk, code, _| desk.settings.pair_code = Some(code),
                            );
                        }),
                    ))
                    .child(
                        pill("Disconnect", false, p)
                            .id("settings-disconnect")
                            .on_click(cx.listener(|desk, _, _, cx| {
                                desk.disconnect();
                                cx.notify();
                            })),
                    ),
            )
            .children(self.settings.pair_code.as_ref().map(|c| {
                div()
                    .font_family(MONO)
                    .text_size(px(15.))
                    .text_color(color(p.lead))
                    .child(format!("Code: {}  ({})", c.code, c.host))
            }))
    }

    fn choose_look(&mut self, dark: bool) {
        self.preferred_dark = Some(dark);
        self.palette = Palette::of(dark);
        if self.palette.save(&crate::shared::server::folder()).is_err() {
            self.error = Some("Couldn’t save the appearance for next time.".into());
        }
    }

    fn settings_look(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        section(p, "Look").child(
            div()
                .flex()
                .gap(px(8.))
                .child(
                    pill("Dark", p.dark, p)
                        .id("look-dark")
                        .on_click(cx.listener(|desk, _, _, cx| {
                            desk.choose_look(true);
                            cx.notify();
                        })),
                )
                .child(
                    pill("Light", !p.dark, p)
                        .id("look-light")
                        .on_click(cx.listener(|desk, _, _, cx| {
                            desk.choose_look(false);
                            cx.notify();
                        })),
                ),
        )
    }

    fn settings_signins(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let rows = self.settings.signins.iter().map(|s| {
            let (label, tone) = match s.state {
                AccountState::Ready => ("Ready", p.green),
                AccountState::Limited => ("Limited", p.amber),
                AccountState::Drifted => ("Needs check", p.amber),
                AccountState::SignedOut => ("Signed out", p.mute),
            };
            div()
                .flex()
                .justify_between()
                .text_size(px(14.))
                .child(format!("{} · {}", s.title, s.account))
                .child(div().text_color(color(tone)).child(label))
        });
        section(p, "Sign-ins").children(rows).child(
            pill("Refresh sign-ins", false, p)
                .id("settings-refresh-logins")
                .on_click(cx.listener(|desk, _, _, cx| {
                    desk.call(
                        cx,
                        async |c| c.check_logins().await,
                        |desk, (), cx| desk.load_settings(cx),
                    );
                })),
        )
    }
}

pub(crate) fn section(p: Palette, title: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .p(px(16.))
        .rounded(px(16.))
        .bg(color(p.card))
        .border_1()
        .border_color(color(p.edge))
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(p.mute))
                .child(title.to_owned()),
        )
}

pub(crate) fn pill(label: &str, lead: bool, p: Palette) -> Div {
    let d = div()
        .px(px(12.))
        .py(px(6.))
        .rounded(px(10.))
        .border_1()
        .border_color(color(p.edge))
        .text_size(px(13.))
        .child(label.to_owned());
    if lead {
        d.bg(color(p.lead)).text_color(color(0xff_ffff))
    } else {
        d
    }
}
