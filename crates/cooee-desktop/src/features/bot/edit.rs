use cooee_ffi::models::{BotDraft, BotSheet, ModelPlan, bot_ready, pick_model};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Doing {
    Save,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Typing {
    Name,
    About,
}

pub(super) struct Editing {
    pub(super) was: BotSheet,
    pub(super) draft: BotDraft,
    pub(super) typing: Typing,
    pub(super) asking: bool,
    pub(super) doing: Option<Doing>,
    pub(super) problem: Option<String>,
}

impl Editing {
    pub(super) fn new(was: BotSheet) -> Self {
        Self {
            draft: was.draft.clone(),
            was,
            typing: Typing::Name,
            asking: false,
            doing: None,
            problem: None,
        }
    }

    pub(super) const fn is_new(&self) -> bool {
        self.was.draft.id.is_empty()
    }

    pub(super) fn ready(&self) -> bool {
        self.doing.is_none() && (self.asking || bot_ready(&self.draft))
    }

    pub(super) const fn words(&self) -> (&'static str, &'static str) {
        match (self.is_new(), self.doing) {
            (true, Some(_)) => ("New bot", "Creating…"),
            (true, None) => ("New bot", "Create bot"),
            (false, Some(_)) => ("Edit bot", "Saving…"),
            (false, None) => ("Edit bot", "Save"),
        }
    }

    pub(super) const fn text(&mut self) -> Option<&mut String> {
        if self.asking || self.doing.is_some() {
            return None;
        }
        Some(match self.typing {
            Typing::Name => &mut self.draft.name,
            Typing::About => &mut self.draft.about,
        })
    }

    pub(super) fn turn(&mut self) {
        self.typing = match self.typing {
            Typing::Name => Typing::About,
            Typing::About => Typing::Name,
        };
    }

    pub(super) fn at(&self, field: Typing) -> bool {
        self.typing == field && self.doing.is_none()
    }

    pub(super) fn pick(&mut self, plan: &ModelPlan, model: String) {
        self.draft = pick_model(self.draft.clone(), plan, model);
    }

    pub(super) fn ask(&mut self) {
        self.asking = self.was.removal.is_some();
        self.problem = None;
    }

    pub(super) fn back(&mut self) -> bool {
        self.problem = None;
        std::mem::take(&mut self.asking)
    }

    pub(super) fn begin(&mut self) -> Option<Doing> {
        if !self.ready() {
            return None;
        }
        self.problem = None;
        self.doing = Some(if self.asking {
            Doing::Remove
        } else {
            Doing::Save
        });
        self.doing
    }

    pub(super) fn failed(&mut self, why: String) {
        self.doing = None;
        self.problem = Some(why);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(agent: &str, usable: bool) -> ModelPlan {
        ModelPlan {
            agent: agent.into(),
            account: None,
            title: agent.into(),
            models: Vec::new(),
            efforts: vec!["high".into()],
            usable,
        }
    }

    fn open(id: &str, removal: Option<&str>) -> Editing {
        Editing::new(BotSheet {
            draft: BotDraft {
                id: id.into(),
                agent: "claude".into(),
                ..BotDraft::default()
            },
            plans: vec![plan("claude", true), plan("codex", true)],
            removal: removal.map(str::to_owned),
        })
    }

    #[test]
    fn a_new_bot_needs_a_name_and_a_refusal_keeps_what_was_typed() {
        let mut new = open("", None);
        assert_eq!(new.words(), ("New bot", "Create bot"));
        assert_eq!(new.begin(), None);
        new.text().unwrap().push_str("Scout");
        new.turn();
        new.text().unwrap().push_str("Finds quiet places.");
        assert_eq!(new.begin(), Some(Doing::Save));
        assert_eq!(new.words().1, "Creating…");
        assert!(new.text().is_none() && new.begin().is_none());
        new.failed("\"Scout\" needs a name of its own".into());
        assert_eq!(new.draft.about, "Finds quiet places.");
        assert_eq!(new.begin(), Some(Doing::Save));
        assert_eq!(new.problem, None);
    }

    #[test]
    fn a_picked_model_keeps_what_was_typed() {
        let mut new = open("", None);
        new.text().unwrap().push_str("Scout");
        let codex = new.was.plans[1].clone();
        new.pick(&codex, "luna".into());
        let d = &new.draft;
        assert_eq!(
            (d.name.as_str(), d.agent.as_str(), d.model.as_str()),
            ("Scout", "codex", "luna")
        );
    }

    #[test]
    fn a_bot_is_removed_only_after_asking_and_chief_never() {
        let mut ada = open("ada", Some("Its rules go with it."));
        ada.draft.name = "Ada".into();
        ada.ask();
        assert!(ada.text().is_none());
        assert!(ada.back() && !ada.back());
        ada.ask();
        assert_eq!(ada.begin(), Some(Doing::Remove));
        ada.failed("No room".into());
        assert!(ada.asking);
        assert_eq!(ada.draft.name, "Ada");

        let mut chief = open("chief", None);
        chief.draft.name = "Boss".into();
        chief.ask();
        assert_eq!(chief.begin(), Some(Doing::Save));
    }
}
