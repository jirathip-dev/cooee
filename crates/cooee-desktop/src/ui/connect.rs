//! Pairing (`mac-connect`, `mac-pair-code`): this Mac's cooee or another address, and the six-digit code
//! `cooee pair` shows. Tab moves between the two fields; Return pairs.

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, StatefulInteractiveElement, Styled, div, px,
};

use super::Desk;
use super::style::color;
use crate::model::server::LOCAL;
use crate::model::theme::Palette;

/// The pairing form.
#[derive(Debug, Clone, Default)]
pub struct Form {
    pub address: String,
    pub code: String,
    /// Typing the code (else the address).
    pub on_code: bool,
    /// What the last try said.
    pub said: String,
}

impl Desk {
    pub(super) fn connect_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let f = &self.connect;
        let pair = div()
            .id("pair")
            .px(px(28.))
            .py(px(10.))
            .rounded(px(22.))
            .bg(color(p.lead))
            .text_color(color(0xff_ffff))
            .font_weight(FontWeight::SEMIBOLD)
            .child("Pair")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.pair(cx);
                cx.notify();
            }));
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(18.))
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child("Connect to a cooee"),
            )
            .child(
                div()
                    .text_color(color(p.mute))
                    .child("Run `cooee pair` on the server and type its code."),
            )
            .child(field(p, "Address", &f.address, LOCAL, !f.on_code))
            .child(field(p, "Code", &f.code, "123456", f.on_code))
            .child(pair)
            .child(div().text_color(color(p.amber)).child(f.said.clone()))
            .children(
                self.error
                    .clone()
                    .map(|e| div().text_color(color(p.red)).child(e)),
            )
            .into_any_element()
    }

    pub(super) fn connect_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let f = &mut self.connect;
        let typing = if f.on_code {
            &mut f.code
        } else {
            &mut f.address
        };
        match k.key.as_str() {
            "tab" => f.on_code = !f.on_code,
            "enter" => return self.pair(cx),
            "backspace" => {
                typing.pop();
            }
            _ if k.modifiers.platform || k.modifiers.control => return,
            _ => match &k.key_char {
                Some(ch) if !ch.chars().any(char::is_control) => typing.push_str(ch),
                _ => return,
            },
        }
        cx.notify();
    }

    /// Pairs with the typed address and code, then keeps the server and opens it.
    pub(super) fn pair(&mut self, cx: &mut Context<Self>) {
        let url = crate::model::server::address(&self.connect.address);
        let code = self.connect.code.clone();
        let link = match super::link::Link::new(cooee_ffi::models::Server {
            url: url.clone(),
            token: None,
        }) {
            Ok(link) => link,
            Err(e) => return self.connect.said = e.to_string(),
        };
        self.connect.said = "Pairing…".into();
        let client = link.client.clone();
        cx.spawn(async move |this, cx| {
            let answer = client.pair(code).await;
            this.update(cx, |desk, cx| {
                desk.paired(url, answer, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn paired(
        &mut self,
        url: String,
        answer: Result<cooee_ffi::models::PairResult, cooee_ffi::FfiError>,
        cx: &mut Context<Self>,
    ) {
        use cooee_ffi::models::{PairResult, Server};
        self.connect.said = match answer {
            Ok(PairResult::Paired { token }) => {
                let saved = Server {
                    url,
                    token: Some(token),
                };
                if let Err(e) = crate::model::server::save(&crate::model::server::folder(), &saved)
                {
                    self.error = Some(format!("Paired, but couldn't keep the token: {e}"));
                }
                self.open_link(saved, cx);
                String::new()
            }
            Ok(PairResult::Wrong { left }) => format!("Wrong code: {left} tries left this minute."),
            Ok(PairResult::Expired) => "No code is open: run `cooee pair` again.".into(),
            Ok(PairResult::Limited { wait }) => format!("Too many tries: wait {wait}s."),
            Err(e) => e.to_string(),
        };
    }
}

/// One labelled field of the form, edged in the lead colour while it's being typed into.
fn field(p: Palette, label: &str, value: &str, placeholder: &str, on: bool) -> Div {
    let shown = if value.is_empty() {
        div()
            .text_color(color(p.mute))
            .child(placeholder.to_owned())
    } else {
        div().child(value.to_owned())
    };
    let edge = if on { p.lead } else { p.edge };
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .text_size(px(13.))
                .text_color(color(p.mute))
                .child(label.to_owned()),
        )
        .child(
            div()
                .w(px(360.))
                .px(px(14.))
                .py(px(10.))
                .rounded(px(12.))
                .bg(color(p.card))
                .border_1()
                .border_color(color(edge))
                .child(shown),
        )
}
