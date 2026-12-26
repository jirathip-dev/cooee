use cooee_proto::api::Home;
use gpui::Context;

use crate::app::Desk;

impl Desk {
    pub(crate) fn reload_home(&mut self, cx: &mut Context<Self>) {
        let ticket = self.guard.begin_home();
        self.call_handled(
            cx,
            async |c| c.get_typed::<Home>("/home").await,
            move |desk, home, cx| {
                if !desk.guard.accept_home(ticket) {
                    return;
                }
                desk.home.load(home, desk.clock());
                desk.check_scope();
                desk.settle_groups();
                desk.settle_notifications(cx);
            },
            move |desk, e, _| {
                if desk.guard.accept_home(ticket) {
                    desk.home.problem = Some(e.to_string());
                }
            },
        );
    }
}
