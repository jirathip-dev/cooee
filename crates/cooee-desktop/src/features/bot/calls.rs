use std::sync::Arc;

use cooee_ffi::FfiError;
use cooee_ffi::client::CooeeClient;
use cooee_ffi::models::BotSheet;
use gpui::Context;

use super::edit::Doing;
use super::sheet::BotEdit;
use crate::app::Desk;

impl Desk {
    pub(crate) fn new_bot(&mut self, cx: &mut Context<Self>) {
        self.call(
            cx,
            async move |c| c.bot_sheet(None).await,
            |desk, sheet, _| desk.show_bot(sheet),
        );
    }

    pub(super) fn edit_bot(&mut self, cx: &mut Context<Self>) {
        let panel = &mut self.parts.panel;
        let Some(bot) = panel.data.as_ref().map(|d| d.persona.id.clone()) else {
            return;
        };
        panel.problem = None;
        let (asked, failed) = (bot.clone(), bot.clone());
        self.call_handled(
            cx,
            async move |c| c.bot_sheet(Some(bot)).await,
            move |desk, sheet, _| {
                if desk.parts.panel.shows(&asked) {
                    desk.show_bot(sheet);
                }
            },
            move |desk, e, _| {
                if desk.parts.panel.shows(&failed) {
                    desk.parts.panel.problem = Some(e.to_string());
                }
            },
        );
    }

    fn show_bot(&mut self, sheet: BotSheet) {
        if !self.has_sheet() {
            self.open_sheet(BotEdit::new(sheet));
        }
    }

    pub(super) fn submit_bot(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.sheet::<BotEdit>() else {
            return;
        };
        match open.on.begin() {
            Some(Doing::Save) => self.save_bot(cx),
            Some(Doing::Remove) => self.remove_bot(cx),
            None => {}
        }
        cx.notify();
    }

    fn save_bot(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.sheet::<BotEdit>() else {
            return;
        };
        let (was, now) = (open.on.was.draft.clone(), open.on.draft.clone());
        let (bot, new) = (now.id.clone(), open.on.is_new());
        let call = async move |c: Arc<CooeeClient>, _| c.save_bot(was, now).await;
        self.change_bot(bot, cx, call, move |desk, answer, cx| match answer {
            Ok(saved) => {
                desk.finish_sheet::<BotEdit>();
                if new {
                    desk.new_chat_for(Some(saved.id));
                }
                desk.reload_home(cx);
            }
            Err(e) => desk.bot_failed(&e),
        });
    }

    fn remove_bot(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.sheet::<BotEdit>() else {
            return;
        };
        let bot = open.on.was.draft.id.clone();
        let gone = bot.clone();
        self.call_handled(
            cx,
            async move |c| c.delete_persona(bot).await,
            move |desk, (), cx| {
                desk.finish_sheet::<BotEdit>();
                if desk.parts.panel.shows(&gone) {
                    desk.close_panel();
                }
                if desk.chat.new.as_ref() == Some(&gone) {
                    desk.new_chat();
                }
                desk.reload_home(cx);
            },
            |desk, e, _| desk.bot_failed(&e),
        );
    }

    fn bot_failed(&mut self, e: &FfiError) {
        if let Some(open) = self.sheet::<BotEdit>() {
            open.on.failed(e.to_string());
        }
    }
}
