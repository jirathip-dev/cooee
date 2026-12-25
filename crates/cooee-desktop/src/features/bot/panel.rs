use std::sync::Arc;

use cooee_ffi::FfiError;
use cooee_ffi::client::CooeeClient;
use cooee_ffi::models::{ModelOffer, PersonaDetail, PersonaPanelData};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::app::Desk;
use crate::features::chat::state::Chat;
use crate::shared::card::{boxed, link, quiet, small};
use crate::shared::icons::icon;
use crate::shared::style::{color, round};

type Line = fn(&Desk, &PersonaPanelData, &mut Context<Desk>) -> Div;

#[rustfmt::skip]
static OWN: &[Line] = &[
    Desk::rules_line,
    Desk::memory_line,
];

#[derive(Default)]
pub(crate) struct BotPanel {
    pub(crate) data: Option<PersonaPanelData>,
    bot: Option<String>,
    models: Vec<ModelOffer>,
    pub(crate) problem: Option<String>,
}

impl BotPanel {
    pub(crate) fn shows(&self, bot: &str) -> bool {
        self.bot.as_deref() == Some(bot)
    }
}

fn model_name(bot: &PersonaDetail, offers: &[ModelOffer]) -> String {
    let own = offers.iter().filter(|o| o.agent == bot.agent);
    let named = own
        .flat_map(|o| &o.models)
        .find(|m| m.id == bot.model)
        .map(|m| m.name.clone());
    let plain = if bot.model.is_empty() {
        &bot.agent
    } else {
        &bot.model
    };
    named.unwrap_or_else(|| plain.clone())
}

impl Desk {
    pub(crate) fn follow_panel(&mut self, cx: &mut Context<Self>) {
        let chat = self.chat.open.as_ref().filter(|_| self.portrait.profile);
        let home = self.home.data.as_ref();
        let thread = chat.and_then(|c| home?.threads.iter().find(|t| t.id == c.thread));
        let bot = thread.map(|t| &t.persona).filter(|id| !id.is_empty());
        if self.parts.panel.bot.as_ref() == bot {
            return;
        }
        self.parts.panel = BotPanel {
            bot: bot.cloned(),
            ..BotPanel::default()
        };
        self.load_panel(cx);
    }

    fn load_panel(&self, cx: &mut Context<Self>) {
        let Some(bot) = self.parts.panel.bot.clone() else {
            return;
        };
        let (asked, failed) = (bot.clone(), bot.clone());
        self.call_handled(
            cx,
            async move |c| {
                let data = c.persona_panel(bot).await?;
                Ok((data, c.models().await.unwrap_or_default()))
            },
            move |desk, (data, models), _| {
                let panel = &mut desk.parts.panel;
                if panel.bot.as_ref() == Some(&asked) {
                    panel.data = Some(data);
                    panel.models = models;
                }
            },
            move |desk, e, _| {
                let panel = &mut desk.parts.panel;
                if panel.bot.as_ref() == Some(&failed) {
                    panel.problem = Some(e.to_string());
                }
            },
        );
    }

    pub(crate) fn change_bot<T: 'static>(
        &self,
        bot: String,
        cx: &mut Context<Self>,
        call: impl AsyncFnOnce(Arc<CooeeClient>, String) -> Result<T, FfiError> + 'static,
        then: impl FnOnce(&mut Self, Result<T, FfiError>, &mut Context<Self>) + 'static,
    ) {
        let changed = bot.clone();
        self.call(
            cx,
            async move |c| Ok(call(c, bot).await),
            move |desk, answer, cx| {
                if desk.parts.panel.bot.as_ref() == Some(&changed) {
                    desk.load_panel(cx);
                }
                then(desk, answer, cx);
            },
        );
    }

    pub(crate) fn change_shown(
        &mut self,
        cx: &mut Context<Self>,
        call: impl AsyncFnOnce(Arc<CooeeClient>, String) -> Result<(), FfiError> + 'static,
    ) {
        let Some(bot) = self.parts.panel.bot.clone() else {
            return;
        };
        self.parts.panel.problem = None;
        let changed = bot.clone();
        self.change_bot(bot, cx, call, move |desk, answer, _| {
            let panel = &mut desk.parts.panel;
            if panel.bot.as_ref() == Some(&changed) {
                panel.problem = answer.err().map(|e| e.to_string());
            }
        });
    }

    pub(crate) fn teach(
        &self,
        panel: &PersonaPanelData,
        action: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        panel.teach.iter().find(|t| t.action == action)?;
        let thread = self.chat.open.as_ref()?.thread.clone();
        let asked = cx.listener(move |desk, _, _, cx| {
            let thread = thread.clone();
            desk.change_shown(cx, async move |c, bot| {
                c.teach_persona(bot, thread, action.to_owned()).await
            });
        });
        Some(link(action, label, self.palette).on_click(asked))
    }

    pub(super) fn bot_panel(&self, chat: &Chat, wide: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let shown = &self.parts.panel;
        let frame = self
            .inspector(320., wide)
            .gap(px(7.))
            .text_size(px(15.))
            .line_height(px(21.))
            .child(self.bot_header(chat, cx));
        let frame = match &shown.data {
            Some(data) => frame
                .child(self.routines_section(data, cx))
                .child(self.skills_section(data, cx))
                .child(self.connectors_section(data, cx))
                .child(boxed(OWN.iter().map(|line| line(self, data, cx)), p).mt(px(6.))),
            None if shown.bot.is_some() && shown.problem.is_none() => {
                frame.child(quiet("Loading…", p).text_center())
            }
            None => frame,
        };
        let problem = shown.problem.clone();
        frame
            .children(problem.map(|said| quiet(said, p).text_color(color(p.red))))
            .into_any_element()
    }

    fn bot_header(&self, chat: &Chat, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let close = round(icon("close", 18., p.foreground), p)
            .id("profile-close")
            .aria_label("Close panel")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.close_panel();
                cx.notify();
            }));
        let shown = &self.parts.panel;
        let bot = shown.data.as_ref().map(|d| &d.persona);
        let name = div()
            .max_w_full()
            .truncate()
            .text_size(px(20.))
            .line_height(px(28.))
            .font_weight(FontWeight::BOLD)
            .child(chat.name.clone());
        let model = bot.map(|b| small(model_name(b, &shown.models), false, p).cursor_default());
        let about = bot.filter(|b| !b.character.is_empty());
        let about = about.map(|b| quiet(b.character.clone(), p).text_center());
        let who = div()
            .flex()
            .flex_col()
            .items_center()
            .mt(px(-34.))
            .child(self.interactive_bird(&chat.name, chat.bird, 76., cx))
            .child(name)
            .children(model.map(|m| m.my(px(5.))))
            .children(about);
        div()
            .flex_none()
            .child(div().flex().justify_end().child(close))
            .child(who)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cooee_ffi::models::ModelEntry;

    #[test]
    fn a_model_shows_its_own_agents_name_for_it() {
        let offer = |agent: &str, name: &str| ModelOffer {
            agent: agent.into(),
            account: String::new(),
            seen: 0,
            models: vec![ModelEntry {
                id: "big".into(),
                name: name.into(),
            }],
        };
        let offers = [offer("other", "Theirs"), offer("claude", "Opus 5.5")];
        let mut bot = PersonaDetail::from(cooee_proto::agents::Agent {
            agent: "claude".into(),
            model: "big".into(),
            ..Default::default()
        });
        assert_eq!(model_name(&bot, &offers), "Opus 5.5");
        bot.model = "small".into();
        assert_eq!(model_name(&bot, &offers), "small");
        bot.model.clear();
        assert_eq!(model_name(&bot, &offers), "claude");
    }
}
