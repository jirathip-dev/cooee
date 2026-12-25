use cooee_ffi::models::PersonaPanelData;
use gpui::{Context, Div};

use crate::app::Desk;
use crate::shared::card::line;

fn count(notes: usize) -> String {
    match notes {
        0 => "Nothing yet".to_owned(),
        1 => "1 note".to_owned(),
        n => format!("{n} notes"),
    }
}

impl Desk {
    pub(crate) fn memory_line(&self, panel: &PersonaPanelData, _: &mut Context<Self>) -> Div {
        line(
            Some("book"),
            "Memory",
            count(panel.notes.len()),
            self.palette,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_counted_in_words() {
        assert_eq!(count(0), "Nothing yet");
        assert_eq!(count(1), "1 note");
        assert_eq!(count(14), "14 notes");
    }
}
