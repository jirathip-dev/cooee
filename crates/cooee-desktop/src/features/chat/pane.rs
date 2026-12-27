use cooee_ffi::models::ModelOffer;
use gpui::ScrollHandle;

use crate::features::chat::answers::Answers;
use crate::features::chat::draft::Composer;
use crate::features::chat::fields::Fields;
use crate::features::chat::state::Chat;
use crate::features::chat::view::reactions::Reacting;

#[derive(Default)]
pub(crate) struct ChatPane {
    pub(crate) open: Option<Chat>,
    pub(crate) new: Option<String>,
    pub(crate) loading_older: bool,
    pub(crate) reload: Reload,
    pub(crate) scroll: ScrollHandle,
    pub(crate) composer: ComposerPane,
    pub(crate) fields: Fields,
    pub(crate) answers: Answers,
    pub(crate) reacting: Reacting,
    pub(crate) sends: u64,
}

#[derive(Default, PartialEq, Eq)]
pub(crate) enum Reload {
    #[default]
    Settled,
    Asked,
    Failed(String),
}

#[derive(Default)]
pub(crate) struct ComposerPane {
    pub(crate) draft: Composer,
    pub(crate) menu: bool,
    pub(crate) models: Option<Vec<ModelOffer>>,
    pub(crate) scroll: ScrollHandle,
}

impl ChatPane {
    pub(crate) fn close_menus(&mut self) {
        self.composer.menu = false;
        self.composer.models = None;
        self.fields.active = None;
    }

    pub(crate) fn showing(&mut self, thread: &str) -> Option<&mut Chat> {
        self.open.as_mut().filter(|c| c.thread == thread)
    }

    pub(super) fn drop_delivered(&mut self) -> bool {
        let chat = self.open.as_ref();
        let draft = &mut self.composer.draft;
        chat.is_some_and(|c| draft.delivered(|id| c.has(id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::chat::fields::Field;

    #[test]
    fn closing_the_menus_keeps_the_draft_and_the_typed_secret() {
        let card = Field::of("t1", 4, "");
        let mut pane = ChatPane::default();
        pane.composer.draft.insert("hello");
        pane.composer.menu = true;
        pane.composer.models = Some(Vec::new());
        pane.fields.typed.insert(card.clone(), "typed".to_owned());
        pane.fields.active = Some(card.clone());
        pane.close_menus();
        assert_eq!(pane.composer.draft.text(), "hello");
        assert!(!pane.composer.menu && pane.composer.models.is_none());
        assert_eq!(pane.fields.active, None);
        assert!(pane.fields.typed.contains_key(&card));
    }
}
