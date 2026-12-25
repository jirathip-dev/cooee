use cooee_ffi::models::SignInRow;
use gpui::{Context, Div, ParentElement, Styled, div, px};

use crate::app::Desk;
use crate::app::sheet::Sheet;
use crate::shared::card::quiet;
use crate::shared::style::color;

pub(super) struct SignOut {
    row: SignInRow,
    busy: bool,
    problem: Option<String>,
}

impl SignOut {
    pub(super) const fn new(row: SignInRow) -> Self {
        Self {
            row,
            busy: false,
            problem: None,
        }
    }
}

impl Sheet for SignOut {
    fn width(&self) -> f32 {
        440.
    }

    fn text(&mut self) -> Option<&mut String> {
        None
    }

    fn busy(&self) -> bool {
        self.busy
    }

    fn submit(&self) -> fn(&mut Desk, &mut Context<Desk>) {
        Desk::sign_out
    }

    fn view(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div {
        let p = desk.palette;
        let title = format!("Sign out of {}?", self.row.name);
        let label = if self.busy {
            "Signing out…"
        } else {
            "Sign out"
        };
        let problem = self.problem.clone();
        let problem = problem.map(|why| quiet(why, p).px_0().mt(px(10.)).text_color(color(p.red)));
        div()
            .child(desk.sheet_title(title, cx))
            .child(div().mt(px(6.)).child(self.row.sign_out_says.clone()))
            .children(problem)
            .child(desk.sheet_buttons(label, !self.busy, cx))
    }
}

impl Desk {
    fn sign_out(&mut self, cx: &mut Context<Self>) {
        let Some(sheet) = self.sheet::<SignOut>().filter(|s| !s.busy) else {
            return;
        };
        sheet.busy = true;
        sheet.problem = None;
        let (provider, account) = (sheet.row.provider.clone(), sheet.row.account.clone());
        self.call_handled(
            cx,
            async move |c| c.login_signout(provider, account).await,
            |desk, (), cx| {
                desk.finish_sheet::<SignOut>();
                desk.list_signins(cx);
            },
            |desk, e, _| {
                if let Some(sheet) = desk.sheet::<SignOut>() {
                    sheet.busy = false;
                    sheet.problem = Some(e.to_string());
                }
            },
        );
        cx.notify();
    }
}
