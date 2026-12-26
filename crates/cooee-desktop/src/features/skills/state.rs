use cooee_ffi::models::{LinkedSkill, SkillItem, skill_draft, skill_title};
use cooee_proto::api::SkillDraft;

use super::words::Words;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Name,
    When,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Edit {
    pub(super) old: SkillDraft,
    pub(super) name: Words,
    pub(super) when: Words,
    pub(super) text: Words,
    pub(super) part: Part,
    pub(super) asking: bool,
}

impl Edit {
    fn new(old: SkillDraft) -> Self {
        Self {
            name: Words::new(&skill_title(&old.name)),
            when: Words::new(&old.description),
            text: Words::new(&old.body),
            part: Part::Text,
            asking: false,
            old,
        }
    }

    fn draft(&self) -> SkillDraft {
        skill_draft(
            &self.old.name,
            self.name.text(),
            self.when.text(),
            self.text.text(),
        )
    }

    pub(super) const fn words(&mut self) -> &mut Words {
        match self.part {
            Part::Name => &mut self.name,
            Part::When => &mut self.when,
            Part::Text => &mut self.text,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Page {
    Ways,
    Link,
    Linked(LinkedSkill),
    Edit(Edit),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Change {
    Teach(String),
    Library(String),
    Read(String),
    Add(LinkedSkill),
    Save(String, SkillDraft),
    Remove(String),
}

#[derive(Debug)]
pub(super) struct Skills {
    pub(super) library: Vec<SkillItem>,
    pub(super) link: Words,
    pub(super) page: Page,
    pub(super) changing: Option<Change>,
    pub(super) problem: Option<String>,
}

impl Skills {
    pub(super) fn ways(library: Vec<SkillItem>) -> Self {
        Self {
            library,
            link: Words::default(),
            page: Page::Ways,
            changing: None,
            problem: None,
        }
    }

    pub(super) fn opened(skill: SkillDraft) -> Self {
        Self {
            page: Page::Edit(Edit::new(skill)),
            ..Self::ways(Vec::new())
        }
    }

    pub(super) fn show(&mut self, page: Page) {
        if self.changing.is_none() {
            self.page = page;
            self.problem = None;
        }
    }

    pub(super) fn ask(&mut self, asking: bool) {
        if self.changing.is_none()
            && let Page::Edit(edit) = &mut self.page
        {
            edit.asking = asking;
            self.problem = None;
        }
    }

    pub(super) fn back(&mut self) -> bool {
        let to = match &self.page {
            Page::Edit(edit) if edit.asking => {
                self.ask(false);
                return true;
            }
            Page::Ways | Page::Edit(_) => return false,
            Page::Link => Page::Ways,
            Page::Linked(_) => Page::Link,
        };
        self.show(to);
        true
    }

    pub(super) const fn words(&mut self) -> Option<&mut Words> {
        if self.changing.is_some() {
            return None;
        }
        match &mut self.page {
            Page::Link => Some(&mut self.link),
            Page::Edit(edit) if !edit.asking => Some(edit.words()),
            _ => None,
        }
    }

    pub(super) const fn lines(&self) -> bool {
        matches!(&self.page, Page::Edit(e) if !e.asking && matches!(e.part, Part::Text))
    }

    pub(super) const fn focus(&mut self, part: Part) {
        if let Page::Edit(edit) = &mut self.page {
            edit.part = part;
        }
    }

    pub(super) const fn next(&mut self) {
        if let Page::Edit(edit) = &mut self.page {
            edit.part = match edit.part {
                Part::Name => Part::When,
                Part::When => Part::Text,
                Part::Text => Part::Name,
            };
        }
    }

    pub(super) fn submitted(&self) -> Option<Change> {
        match &self.page {
            Page::Ways => None,
            Page::Link => {
                let link = self.link.text().trim();
                (!link.is_empty()).then(|| Change::Read(link.to_owned()))
            }
            Page::Linked(shown) => Some(Change::Add(shown.clone())),
            Page::Edit(edit) if edit.asking => Some(Change::Remove(edit.old.name.clone())),
            Page::Edit(edit) => {
                let draft = edit.draft();
                (draft != edit.old).then(|| Change::Save(edit.old.name.clone(), draft))
            }
        }
    }

    pub(super) fn begin(&mut self, change: Change) -> bool {
        let free = self.changing.is_none();
        if free {
            self.changing = Some(change);
            self.problem = None;
        }
        free
    }

    pub(super) fn finish(&mut self, answer: Result<Option<LinkedSkill>, String>) -> bool {
        self.changing = None;
        match answer {
            Ok(Some(shown)) => self.page = Page::Linked(shown),
            Ok(None) => return true,
            Err(why) => self.problem = Some(why),
        }
        false
    }
}

#[cfg(test)]
mod tests;
