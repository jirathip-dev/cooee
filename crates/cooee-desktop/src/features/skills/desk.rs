use std::sync::Arc;

use cooee_ffi::FfiError;
use cooee_ffi::client::CooeeClient;
use cooee_ffi::models::{LinkedSkill, PersonaPanelData, skill_title};
use cooee_proto::api::SkillDraft;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, div, px,
};

use super::state::{Change, Skills};
use super::view::SkillSheet;
use crate::app::Desk;
use crate::shared::card::{boxed, head, line, link, quiet};

async fn make(
    c: Arc<CooeeClient>,
    bot: String,
    change: Change,
) -> Result<Option<LinkedSkill>, FfiError> {
    match change {
        Change::Teach(thread) => c.teach_persona(bot, thread, "skill".to_owned()).await?,
        Change::Library(name) => drop(c.add_library_skill(bot, name).await?),
        Change::Read(link) => return c.read_skill_link(bot, link).await.map(Some),
        Change::Add(shown) => drop(c.add_linked_skill(bot, shown).await?),
        Change::Save(name, draft) => drop(c.save_skill(bot, name, draft).await?),
        Change::Remove(name) => c.delete_skill(bot, name).await?,
    }
    Ok(None)
}

impl Desk {
    pub(crate) fn skills_section(&self, panel: &PersonaPanelData, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let rows = panel.skills.iter().map(|s| {
            let name = s.name.clone();
            let row = line(None, skill_title(&s.name), s.description.clone(), p)
                .id(SharedString::from(format!("skill-{name}")))
                .cursor_pointer()
                .on_click(cx.listener(move |desk, _, _, cx| {
                    desk.open_skill(name.clone(), cx);
                    cx.notify();
                }));
            div().child(row)
        });
        let rows: Vec<_> = rows.collect();
        let list = if rows.is_empty() {
            quiet("None yet.", p)
        } else {
            boxed(rows, p)
        };
        let teach = link("skill", "Teach", p).on_click(cx.listener(|desk, _, _, cx| {
            desk.open_ways();
            cx.notify();
        }));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(7.))
            .child(head("Skills", p).child(teach))
            .child(list)
    }

    fn skill_sheet(&self, skills: Skills) -> Option<SkillSheet> {
        let bot = &self.parts.panel.data.as_ref()?.persona;
        let thread = self.chat.open.as_ref().map(|open| open.thread.clone());
        let bot = (bot.id.clone(), bot.name.clone());
        Some(SkillSheet::new(bot, thread, skills))
    }

    fn open_ways(&mut self) {
        let panel = self.parts.panel.data.as_ref();
        let library = panel.map_or_else(Vec::new, |d| d.library.clone());
        if let Some(sheet) = self.skill_sheet(Skills::ways(library)) {
            self.open_sheet(sheet);
        }
    }

    fn open_skill(&mut self, name: String, cx: &mut Context<Self>) {
        let bot = self.parts.panel.data.as_ref().map(|d| d.persona.id.clone());
        let Some(bot) = bot else {
            return;
        };
        self.parts.panel.problem = None;
        let (asked, shown) = (bot.clone(), bot.clone());
        self.call_handled(
            cx,
            async move |c| c.skill(asked, name).await,
            move |desk, skill: SkillDraft, _| {
                if desk.parts.panel.shows(&bot)
                    && !desk.has_sheet()
                    && let Some(sheet) = desk.skill_sheet(Skills::opened(skill))
                {
                    desk.open_sheet(sheet);
                }
            },
            move |desk, e, _| {
                if desk.parts.panel.shows(&shown) {
                    desk.parts.panel.problem = Some(e.to_string());
                }
            },
        );
    }

    pub(super) fn in_skills(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut SkillSheet)) {
        if let Some(sheet) = self.sheet::<SkillSheet>() {
            act(sheet);
        }
        cx.notify();
    }

    pub(super) fn submit_skill(&mut self, cx: &mut Context<Self>) {
        let sheet = self.sheet::<SkillSheet>();
        if let Some(change) = sheet.and_then(|s| s.skills.submitted()) {
            self.change_skill(change, cx);
        }
    }

    pub(super) fn change_skill(&mut self, change: Change, cx: &mut Context<Self>) {
        let Some(sheet) = self.sheet::<SkillSheet>() else {
            return;
        };
        if !sheet.skills.begin(change.clone()) {
            return;
        }
        let bot = sheet.bot.0.clone();
        self.change_bot(
            bot,
            cx,
            async move |c, bot| make(c, bot, change).await,
            |desk, answer, _| {
                let answer = answer.map_err(|e| e.to_string());
                let sheet = desk.sheet::<SkillSheet>();
                if sheet.is_some_and(|s| s.skills.finish(answer)) {
                    desk.finish_sheet::<SkillSheet>();
                }
            },
        );
        cx.notify();
    }
}
