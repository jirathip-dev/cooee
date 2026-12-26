use cooee_viewer::mac;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};

use super::state::Permission;
use crate::app::Desk;
use crate::features::settings::Page;
use crate::shared::card::{boxed, line, small};
use crate::shared::style::switch;

const SYSTEM_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.Notifications-Settings.extension";

pub(crate) static PAGE: Page = Page {
    name: "Notifications",
    glyph: "bell",
    load: Desk::load_notifications,
    view: Desk::notifications_page,
};

fn system_settings() -> String {
    mac::bundle_id().map_or_else(
        || SYSTEM_SETTINGS.to_owned(),
        |id| format!("{SYSTEM_SETTINGS}?id={id}"),
    )
}

impl Desk {
    fn notifications_page(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let notices = &self.notifications.notices;
        let on = notices.on();
        let turn = div()
            .id("notifications-on")
            .cursor_pointer()
            .aria_label(if on { "Turn off" } else { "Turn on" })
            .child(switch(on, p))
            .on_click(cx.listener(move |desk, _, _, cx| desk.turn_notifications(!on, cx)));
        let about = "When a bot needs you, finishes or can’t reply.";
        let first = line(None, "Notify me on this Mac", about, p).child(turn);
        let blocked = notices.permission == Permission::Blocked;
        let problem = notices.problem().map(|(title, how)| {
            let open = blocked.then(|| {
                small("Open System Settings", true, p)
                    .id("notifications-allow")
                    .on_click(|_, _, cx| cx.open_url(&system_settings()))
            });
            line(None, title, how, p).children(open)
        });
        let lines = std::iter::once(first).chain(problem);
        div().flex().flex_col().gap(px(9.)).child(boxed(lines, p))
    }
}
