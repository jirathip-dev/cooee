use cooee_ffi::models::{AccountState, SignInRow};
use gpui::{Context, Div, ParentElement, StatefulInteractiveElement, Styled, div, px};

use crate::app::Desk;
use crate::features::settings::Page;
use crate::shared::card::{boxed, head, line, link, quiet};

pub(crate) static PAGE: Page = Page {
    name: "Sign-ins",
    glyph: "key",
    load: Desk::load_signins,
    view: Desk::signins_page,
};

#[derive(Default)]
pub(crate) struct SignIns {
    rows: Vec<SignInRow>,
}

const fn said(state: AccountState) -> &'static str {
    match state {
        AccountState::Ready => "Signed in",
        AccountState::Limited => "Signed in · limit reached",
        AccountState::Drifted => "Needs a new sign-in",
        AccountState::SignedOut => "Not signed in",
    }
}

impl Desk {
    fn load_signins(&self, cx: &mut Context<Self>) {
        self.call(
            cx,
            async |c| c.signins().await,
            |desk, rows, _| desk.parts.signins.rows = rows,
        );
    }

    fn signins_page(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let check =
            link("check-signins", "Check again", p).on_click(cx.listener(|desk, _, _, cx| {
                desk.call(
                    cx,
                    async |c| c.check_logins().await,
                    |desk, (), cx| desk.load_signins(cx),
                );
            }));
        let rows = self.parts.signins.rows.iter();
        let rows = rows.map(|row| line(None, row.title.clone(), said(row.state), p));
        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(quiet(
                "These accounts live on your Mini. Bots use them without ever holding them.",
                p,
            ))
            .child(head("Accounts", p).child(check))
            .child(boxed(rows, p))
    }
}
