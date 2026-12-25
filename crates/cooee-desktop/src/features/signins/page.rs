use std::time::Duration;

use cooee_ffi::models::{AccountState, SignInRow};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Point, SharedString, StatefulInteractiveElement, Styled,
    div, px,
};

use super::sign_out::SignOut;
use crate::app::Desk;
use crate::features::settings::Page;
use crate::shared::card::{boxed, quiet, small};
use crate::shared::menu;
use crate::shared::style::color;

#[derive(Debug)]
pub(super) struct AccountMenu {
    provider: String,
    at: Point<Pixels>,
}

const CHECKED: Duration = Duration::from_secs(5);

pub(crate) static PAGE: Page = Page {
    name: "Sign-ins",
    glyph: "key",
    load: Desk::load_signins,
    view: Desk::signins_page,
};

impl Desk {
    fn load_signins(&self, cx: &mut Context<Self>) {
        self.list_signins(cx);
        self.call(
            cx,
            async |c| c.check_logins().await,
            |_, (), cx| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(CHECKED).await;
                    this.update(cx, |desk, cx| desk.list_signins(cx)).ok();
                })
                .detach();
            },
        );
    }

    pub(super) fn list_signins(&self, cx: &mut Context<Self>) {
        self.call(
            cx,
            async |c| c.signins().await,
            |desk, rows, _| desk.parts.signins.rows = rows,
        );
    }

    fn signins_page(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let about = "These accounts live on your Mini. Bots use them without ever holding them.";
        let rows = self.parts.signins.rows.iter();
        let rows: Vec<Div> = rows.map(|row| self.signin_row(row, cx)).collect();
        let list = (!rows.is_empty()).then(|| boxed(rows, p));
        let card = self.parts.signins.card.as_ref();
        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(
                quiet(about, p)
                    .px_0()
                    .text_size(px(15.))
                    .line_height(px(21.)),
            )
            .children(list)
            .children(card.map(|card| self.signin_card(card, cx)))
    }

    pub(crate) fn signin_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.parts.signins.menu.as_ref()?;
        let provider = open.provider.clone();
        let add = menu::line("Add another account", self.palette)
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.parts.signins.menu = None;
                desk.sign_in(&provider, None, cx);
            }))
            .into_any_element();
        let close = cx.listener(|desk, _, _, cx| {
            desk.parts.signins.menu = None;
            cx.notify();
        });
        Some(menu::popup(open.at, [add], self.palette, close))
    }

    fn signin_row(&self, row: &SignInRow, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let id = |what: &str| SharedString::from(format!("{what}-{}", row.id));
        let mine = row.clone();
        let button = match row.state {
            AccountState::SignedOut | AccountState::Drifted => Some(
                small("Sign in", true, p)
                    .id(id("sign-in"))
                    .on_click(cx.listener(move |desk, _, _, cx| {
                        desk.sign_in(&mine.provider, Some(&mine.account), cx);
                    })),
            ),
            _ if row.can_sign_out => Some(small("Sign out", false, p).id(id("sign-out")).on_click(
                cx.listener(move |desk, _, _, cx| {
                    desk.open_sheet(SignOut::new(mine.clone()));
                    cx.notify();
                }),
            )),
            _ => None,
        };
        let name = div()
            .truncate()
            .font_weight(FontWeight::SEMIBOLD)
            .child(row.name.clone());
        let about = div()
            .truncate()
            .text_size(px(13.))
            .line_height(px(18.))
            .text_color(color(p.mute))
            .child(row.about.clone());
        let provider = row.provider.clone();
        let menu = cx.listener(move |desk, e: &MouseDownEvent, _, cx| {
            desk.parts.signins.menu = Some(AccountMenu {
                provider: provider.clone(),
                at: e.position,
            });
            cx.notify();
        });
        div()
            .on_mouse_down(MouseButton::Right, menu)
            .flex()
            .items_center()
            .gap(px(11.))
            .px(px(13.))
            .py(px(10.))
            .min_h(px(60.))
            .child(div().flex_1().min_w_0().child(name).child(about))
            .children(button)
    }
}
