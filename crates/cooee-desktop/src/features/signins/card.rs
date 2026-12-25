use std::time::Duration;

use cooee_proto::logins::SignInStep;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, ClipboardItem, Context, Div, FontWeight, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement, Styled, div, px,
};

use super::state::{Card, Next};
use crate::app::Desk;
use crate::features::chat::fields::Field;
use crate::shared::style::{MONO, button, color};
use crate::shared::theme::Palette;

const ASK_AGAIN: Duration = Duration::from_secs(1);

fn code_box(code: &str, p: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .gap(px(3.))
        .px(px(16.))
        .py(px(7.))
        .rounded(px(11.))
        .bg(color(p.background))
        .font_family(MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(24.))
        .line_height(px(28.))
        .children(code.chars().map(|c| div().child(c.to_string())))
}

impl Desk {
    pub(super) fn sign_in(
        &mut self,
        provider: &str,
        account: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if let Some(turn) = self.parts.signins.begin(provider, account) {
            self.start_sign_in(turn, false, cx);
        }
        cx.notify();
    }

    fn start_sign_in(&mut self, turn: u64, cancel: bool, cx: &mut Context<Self>) {
        let Some(card) = self.parts.signins.card(turn) else {
            return;
        };
        let (provider, account) = (card.provider.clone(), card.account.clone());
        self.chat.fields.leave_sign_in();
        self.call_handled(
            cx,
            async move |c| {
                if cancel {
                    c.login_cancel(provider.clone()).await?;
                }
                let new = account.is_none();
                c.login_start(provider, account, new).await
            },
            move |desk, (), cx| desk.follow_sign_in(turn, cx),
            move |desk, e, _| desk.parts.signins.refused(turn, e.to_string()),
        );
    }

    fn follow_sign_in(&mut self, turn: u64, cx: &mut Context<Self>) {
        let Some(card) = self.parts.signins.card(turn) else {
            return;
        };
        let provider = card.provider.clone();
        self.call_handled(
            cx,
            async move |c| c.login_view(provider).await,
            move |desk, screen, cx| desk.hear_sign_in(turn, Ok(screen), cx),
            move |desk, e, cx| desk.hear_sign_in(turn, Err(e.to_string()), cx),
        );
    }

    fn hear_sign_in(
        &mut self,
        turn: u64,
        answer: Result<cooee_ffi::models::LoginScreen, String>,
        cx: &mut Context<Self>,
    ) {
        match self.parts.signins.heard(turn, answer) {
            Next::Stop => {}
            Next::Close => {
                self.chat.fields.leave_sign_in();
                self.list_signins(cx);
            }
            Next::Wait => {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(ASK_AGAIN).await;
                    this.update(cx, |desk, cx| desk.follow_sign_in(turn, cx))
                        .ok();
                })
                .detach();
            }
        }
    }

    pub(crate) fn send_sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(turn) = self.parts.signins.turn() else {
            return;
        };
        let Some(card) = self.parts.signins.card(turn).filter(|c| !c.busy) else {
            return;
        };
        let provider = card.provider.clone();
        let field = Field::sign_in(&provider);
        let text = self.chat.fields.typed(&field).to_owned();
        card.busy = true;
        self.call_handled(
            cx,
            async move |c| c.login_send(provider, text).await,
            move |desk, (), _| {
                if desk.parts.signins.tried(turn, Ok(())) {
                    desk.chat.fields.leave_sign_in();
                }
            },
            move |desk, e, _| {
                desk.parts.signins.tried(turn, Err(e.to_string()));
            },
        );
        cx.notify();
    }

    fn paste_sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(card) = &self.parts.signins.card else {
            return;
        };
        let field = Field::sign_in(&card.provider);
        if self.chat.fields.typed(&field).is_empty()
            && let Some(text) = cx.read_from_clipboard().and_then(|c| c.text())
        {
            let text = text.trim().to_owned();
            self.chat.fields.typed.insert(field, text);
        }
        self.send_sign_in(cx);
    }

    fn cancel_sign_in(&mut self, turn: u64, cx: &mut Context<Self>) {
        let Some(card) = self.parts.signins.card(turn).filter(|c| !c.busy) else {
            return;
        };
        card.busy = true;
        let provider = card.provider.clone();
        self.call_handled(
            cx,
            async move |c| c.login_cancel(provider).await,
            move |desk, (), cx| {
                if desk.parts.signins.card(turn).is_some() {
                    desk.parts.signins.card = None;
                    desk.chat.fields.leave_sign_in();
                }
                desk.list_signins(cx);
            },
            move |desk, e, _| {
                desk.parts.signins.tried(turn, Err(e.to_string()));
            },
        );
        cx.notify();
    }

    pub(super) fn signin_card(&self, card: &Card, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let says = card.screen.says.lines().map(|l| div().child(l.to_owned()));
        let says = div()
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(color(p.mute))
            .children(says);
        let wrong = card.wrong().into_iter().map(|why| {
            div()
                .mt(px(4.))
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(color(p.red))
                .child(why.to_owned())
        });
        div()
            .flex_none()
            .mt(px(4.))
            .p(px(14.))
            .rounded(px(18.))
            .bg(color(p.card))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(card.screen.title.clone()),
            )
            .child(says)
            .children(wrong)
            .child(self.signin_buttons(card, cx))
    }

    fn signin_buttons(&self, card: &Card, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let turn = self.parts.signins.turn().unwrap_or_default();
        let label = if card.over() { "Close" } else { "Cancel" };
        let cancel = button(label, false, p)
            .id("signin-cancel")
            .when(card.busy, |d| d.opacity(0.45))
            .on_click(cx.listener(move |desk, _, _, cx| desk.cancel_sign_in(turn, cx)));
        let row = div().mt(px(12.)).flex().items_center().gap(px(10.));
        let row =
            match card.screen.step {
                SignInStep::EnterCode => row
                    .children(self.signin_code(card, cx))
                    .children(self.signin_page(card, cx)),
                SignInStep::PasteCode | SignInStep::PasteAddress => row
                    .children(self.signin_page(card, cx))
                    .children(self.signin_paste(card, cx)),
                SignInStep::Failed | SignInStep::Unclear => {
                    let stuck = card.screen.step == SignInStep::Unclear;
                    row.child(button("Try again", true, p).id("signin-again").on_click(
                        cx.listener(move |desk, _, _, cx| {
                            if let Some(turn) = desk.parts.signins.again() {
                                desk.start_sign_in(turn, stuck, cx);
                            }
                            cx.notify();
                        }),
                    ))
                }
                _ => row,
            };
        row.child(div().flex_1().when(asks(card), gpui::Styled::flex_none))
            .child(cancel)
    }

    fn signin_page(&self, card: &Card, cx: &mut Context<Self>) -> Option<AnyElement> {
        let link = card.screen.link.clone()?;
        let open = button("Open page", true, self.palette)
            .id("signin-open")
            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&link)));
        Some(open.into_any_element())
    }

    fn signin_code(&self, card: &Card, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(code) = card.screen.code.clone() else {
            return Vec::new();
        };
        let p = self.palette;
        let shown = code_box(&code, p).into_any_element();
        let label = if card.copied { "Copied" } else { "Copy" };
        let copy = button(label, false, p)
            .id("signin-copy")
            .on_click(cx.listener(move |desk, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                if let Some(card) = &mut desk.parts.signins.card {
                    card.copied = true;
                }
                cx.notify();
            }));
        vec![shown, copy.into_any_element()]
    }

    fn signin_paste(&self, card: &Card, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let field = Field::sign_in(&card.provider);
        let typed = !self.chat.fields.typed(&field).is_empty();
        let label = if typed { "Send" } else { "Paste" };
        let hint = if card.screen.step == SignInStep::PasteAddress {
            "Paste the address"
        } else {
            "Paste the code"
        };
        let field = self.field(field, hint, false, cx);
        let send = button(label, false, self.palette)
            .id("signin-paste")
            .when(card.busy, |d| d.opacity(0.45))
            .on_click(cx.listener(|desk, _, _, cx| desk.paste_sign_in(cx)));
        vec![
            div().flex_1().min_w_0().child(field).into_any_element(),
            send.into_any_element(),
        ]
    }
}

const fn asks(card: &Card) -> bool {
    matches!(
        card.screen.step,
        SignInStep::PasteCode | SignInStep::PasteAddress
    )
}
