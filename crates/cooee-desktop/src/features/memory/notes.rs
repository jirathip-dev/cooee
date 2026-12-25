use cooee_ffi::models::MemoryNote;

pub(super) fn count(notes: usize) -> String {
    match notes {
        0 => "Nothing yet".to_owned(),
        1 => "1 note".to_owned(),
        n => format!("{n} notes"),
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    List,
    Note {
        old: Option<MemoryNote>,
        text: String,
    },
    Clear,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Change {
    Add(String),
    Edit(String, String),
    Forget(String),
    Clear,
}

#[derive(Debug, Default)]
pub(super) struct Notes {
    pub(super) all: Vec<MemoryNote>,
    pub(super) page: Page,
    pub(super) changing: Option<Change>,
    pub(super) problem: Option<String>,
}

impl Notes {
    pub(super) fn new(all: Vec<MemoryNote>) -> Self {
        Self {
            all,
            ..Self::default()
        }
    }

    pub(super) fn show(&mut self, page: Page) {
        if self.changing.is_none() {
            self.page = page;
            self.problem = None;
        }
    }

    pub(super) fn open(&mut self, id: Option<&str>) {
        let old = id.and_then(|id| self.all.iter().find(|n| n.id == id).cloned());
        let text = old.as_ref().map_or_else(String::new, |n| n.text.clone());
        self.show(Page::Note { old, text });
    }

    pub(super) fn back(&mut self) -> bool {
        let inside = self.page != Page::List;
        self.show(Page::List);
        inside
    }

    pub(super) const fn text(&mut self) -> Option<&mut String> {
        match &mut self.page {
            Page::Note { text, .. } if self.changing.is_none() => Some(text),
            _ => None,
        }
    }

    pub(super) fn submitted(&self) -> Option<Change> {
        match &self.page {
            Page::List => None,
            Page::Clear => Some(Change::Clear),
            Page::Note { old, text } => {
                let text = text.trim();
                let same = old.as_ref().is_some_and(|n| n.text == text);
                let change = match old {
                    Some(old) => Change::Edit(old.id.clone(), text.to_owned()),
                    None => Change::Add(text.to_owned()),
                };
                (!text.is_empty() && !same).then_some(change)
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

    pub(super) fn finish(&mut self, answer: Result<Option<MemoryNote>, String>) {
        let Some(change) = self.changing.take() else {
            return;
        };
        let kept = match answer {
            Ok(kept) => kept,
            Err(why) => {
                self.problem = Some(why);
                return;
            }
        };
        match change {
            Change::Add(_) | Change::Edit(..) => {
                if let Some(note) = kept {
                    self.put(note);
                }
            }
            Change::Forget(id) => self.all.retain(|n| n.id != id),
            Change::Clear => self.all.clear(),
        }
        self.page = Page::List;
    }

    fn put(&mut self, note: MemoryNote) {
        match self.all.iter_mut().find(|n| n.id == note.id) {
            Some(old) => *old = note,
            None => self.all.insert(0, note),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: &str, text: &str) -> MemoryNote {
        MemoryNote {
            id: id.into(),
            text: text.into(),
            by: "persona".into(),
            at: 0,
        }
    }

    fn typed(notes: &mut Notes, new: &str) -> Change {
        new.clone_into(notes.text().unwrap());
        let change = notes.submitted().unwrap();
        assert!(notes.begin(change.clone()));
        change
    }

    #[test]
    fn notes_are_counted_in_words() {
        assert_eq!(count(0), "Nothing yet");
        assert_eq!(count(1), "1 note");
        assert_eq!(count(14), "14 notes");
    }

    #[test]
    fn a_note_is_added_edited_and_forgotten() {
        let mut notes = Notes::new(vec![note("a", "Likes tea")]);
        notes.open(None);
        assert_eq!(notes.submitted(), None);
        assert_eq!(
            typed(&mut notes, " Sam is vegetarian "),
            Change::Add("Sam is vegetarian".into())
        );
        notes.finish(Ok(Some(note("b", "Sam is vegetarian"))));
        assert_eq!(notes.page, Page::List);
        notes.open(Some("a"));
        assert_eq!(notes.submitted(), None);
        assert_eq!(
            typed(&mut notes, "Likes green tea"),
            Change::Edit("a".into(), "Likes green tea".into())
        );
        notes.finish(Ok(Some(note("a", "Likes green tea"))));
        assert_eq!(
            notes.all,
            [note("b", "Sam is vegetarian"), note("a", "Likes green tea")]
        );
        notes.open(Some("b"));
        assert!(notes.begin(Change::Forget("b".into())));
        notes.finish(Ok(None));
        assert_eq!(notes.all, [note("a", "Likes green tea")]);
    }

    #[test]
    fn a_refused_change_says_why_and_keeps_what_was_typed() {
        let mut notes = Notes::new(vec![note("a", "Likes tea")]);
        notes.open(Some("a"));
        typed(&mut notes, "Likes milk");
        assert_eq!(notes.text(), None);
        assert!(!notes.begin(Change::Clear));
        notes.finish(Err("No room for it".into()));
        assert_eq!(notes.problem.as_deref(), Some("No room for it"));
        assert_eq!(notes.text().unwrap(), "Likes milk");
        assert_eq!(notes.all, [note("a", "Likes tea")]);
        assert!(notes.back());
        assert_eq!(notes.problem, None);
        assert!(!notes.back());
    }

    #[test]
    fn forgetting_everything_asks_first() {
        let mut notes = Notes::new(vec![note("a", "Likes tea"), note("b", "Likes milk")]);
        assert_eq!(notes.submitted(), None);
        notes.show(Page::Clear);
        let change = notes.submitted().unwrap();
        assert!(notes.begin(change));
        notes.finish(Ok(None));
        assert_eq!((notes.all.len(), &notes.page), (0, &Page::List));
    }

    #[test]
    fn a_note_the_bot_already_keeps_is_not_listed_twice() {
        let mut notes = Notes::new(vec![note("a", "Likes tea")]);
        notes.open(None);
        typed(&mut notes, "Likes tea");
        notes.finish(Ok(Some(note("a", "Likes tea"))));
        assert_eq!(notes.all, [note("a", "Likes tea")]);
    }
}
