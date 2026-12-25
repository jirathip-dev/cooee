use cooee_proto::api::{
    Happening, Repeat, RoutineDraft, RoutineFault, RoutineField, RoutineSheet, Weekday,
};
use gpui::{Pixels, Point};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Menu {
    Repeat,
    Event,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Doing {
    Save,
    Delete,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) enum Key {
    #[default]
    Hidden,
    Asked,
    Shown(String),
    Failed(String),
}

pub(super) struct Routine {
    pub(super) thread: String,
    pub(super) bot: (String, String),
    pub(super) sheet: RoutineSheet,
    pub(super) waits: bool,
    pub(super) event: Option<Happening>,
    pub(super) field: RoutineField,
    pub(super) doing: Option<Doing>,
    pub(super) asking: bool,
    pub(super) key: Key,
    pub(super) menu: Option<(Menu, Point<Pixels>)>,
    had: Repeat,
    tried: bool,
    refused: Option<(RoutineDraft, RoutineFault)>,
}

impl Routine {
    pub(super) fn new(thread: String, bot: (String, String), sheet: RoutineSheet) -> Self {
        let event = sheet.draft.event;
        let field = if sheet.id.is_empty() {
            RoutineField::Name
        } else {
            RoutineField::Prompt
        };
        Self {
            waits: event.is_some(),
            event: event.or(sheet.offers.first().copied()),
            thread,
            bot,
            field,
            doing: None,
            asking: false,
            key: Key::Hidden,
            menu: None,
            had: sheet.draft.repeat,
            tried: false,
            refused: None,
            sheet,
        }
    }

    pub(super) const fn is_new(&self) -> bool {
        self.sheet.id.is_empty()
    }

    pub(super) fn draft(&self) -> RoutineDraft {
        RoutineDraft {
            event: self.event.filter(|_| self.waits),
            ..self.sheet.draft.clone()
        }
    }

    pub(super) fn events(&self) -> Vec<Happening> {
        let had = self.sheet.draft.event;
        let had = had.filter(|e| !self.sheet.offers.contains(e));
        self.sheet.offers.iter().copied().chain(had).collect()
    }

    pub(super) fn repeats(&self) -> Vec<Repeat> {
        let all = Repeat::ALL.into_iter();
        all.filter(|r| *r != Repeat::Custom || self.had == Repeat::Custom)
            .collect()
    }

    pub(super) fn faults(&self) -> Vec<RoutineFault> {
        let draft = self.draft();
        let refused = self.refused.iter().filter(|(d, _)| *d == draft);
        let refused = refused.map(|(_, f)| f.clone());
        let mut faults = if self.tried {
            draft.faults()
        } else {
            Vec::new()
        };
        faults.extend(refused);
        faults
    }

    pub(super) fn fault(&self, field: Option<RoutineField>) -> Option<String> {
        let shown = |f: &RoutineFault| match f.field {
            Some(f) if self.shows(f) => Some(f),
            _ => None,
        };
        let faults = self.faults().into_iter();
        faults.filter(|f| shown(f) == field).map(|f| f.why).next()
    }

    fn shows(&self, field: RoutineField) -> bool {
        match field {
            RoutineField::Name | RoutineField::Prompt => true,
            RoutineField::Event => self.waits,
            RoutineField::Repo | RoutineField::Events => {
                self.waits && self.event == Some(Happening::Github)
            }
            RoutineField::Repeat => !self.waits,
            RoutineField::Time => !self.waits && self.sheet.draft.repeat != Repeat::Custom,
            RoutineField::Days => !self.waits && self.sheet.draft.repeat == Repeat::Weekly,
            RoutineField::Date => !self.waits && self.sheet.draft.repeat == Repeat::Once,
        }
    }

    fn fields(&self) -> Vec<RoutineField> {
        let typed = [
            RoutineField::Name,
            RoutineField::Repeat,
            RoutineField::Date,
            RoutineField::Time,
            RoutineField::Repo,
            RoutineField::Events,
            RoutineField::Prompt,
        ];
        let draft = &self.sheet.draft;
        let picked = |f| f == RoutineField::Repeat && draft.repeat != Repeat::Custom;
        let fixed = |f| f == RoutineField::Prompt && draft.script;
        let typed = typed.into_iter().filter(|f| self.shows(*f));
        typed.filter(|f| !picked(*f) && !fixed(*f)).collect()
    }

    pub(super) fn focus(&self) -> Option<RoutineField> {
        Some(self.field).filter(|f| self.fields().contains(f) && !self.asking)
    }

    pub(super) fn focus_next(&mut self) {
        let fields = self.fields();
        let at = fields.iter().position(|f| *f == self.field);
        let next = at.map_or(0, |at| at + 1);
        if let Some(field) = fields.get(next).or(fields.first()) {
            self.field = *field;
        }
    }

    pub(super) fn typed(&mut self) -> Option<&mut String> {
        let field = self.focus().filter(|_| self.doing.is_none())?;
        let draft = &mut self.sheet.draft;
        match field {
            RoutineField::Name => Some(&mut draft.name),
            RoutineField::Repeat => Some(&mut draft.cron),
            RoutineField::Date => Some(&mut draft.date),
            RoutineField::Time => Some(&mut draft.time),
            RoutineField::Repo => Some(&mut draft.repo),
            RoutineField::Events => Some(&mut draft.events),
            RoutineField::Prompt => Some(&mut draft.prompt),
            RoutineField::Event | RoutineField::Days => None,
        }
    }

    pub(super) fn toggle(&mut self, day: Weekday) {
        let days = &mut self.sheet.draft.days;
        match days.iter().position(|d| *d == day) {
            Some(at) => drop(days.remove(at)),
            None => days.push(day),
        }
    }

    pub(super) fn address(&self) -> Option<&str> {
        let hook = self.waits && self.event == Some(Happening::Webhook);
        self.sheet.url.as_deref().filter(|_| hook)
    }

    pub(super) fn try_save(&mut self) -> Option<RoutineDraft> {
        if self.doing.is_some() || self.asking || (self.waits && self.event.is_none()) {
            return None;
        }
        self.tried = true;
        self.refused = None;
        let draft = self.draft();
        if !draft.faults().is_empty() {
            return None;
        }
        self.doing = Some(Doing::Save);
        Some(draft)
    }

    pub(super) fn saved(&mut self, sheet: RoutineSheet) -> bool {
        self.doing = None;
        let address = sheet.url.is_some() && self.sheet.url.is_none();
        if address {
            let bot = self.bot.clone();
            *self = Self::new(self.thread.clone(), bot, sheet);
        }
        !address
    }

    pub(super) fn failed(&mut self, said: &str) {
        self.doing = None;
        self.asking = false;
        self.refused = Some((self.draft(), RoutineFault::read(said)));
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
