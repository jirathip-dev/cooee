use std::collections::HashMap;

use cooee_ffi::models::ModelOffer;
use gpui::ScrollHandle;

use crate::features::chat::draft::Composer;
use crate::features::chat::state::Chat;

#[derive(Default)]
pub(crate) struct ChatPane {
    pub(crate) open: Option<Chat>,
    pub(crate) new: Option<String>,
    pub(crate) loading_older: bool,
    pub(crate) scroll: ScrollHandle,
    pub(crate) composer: ComposerPane,
    pub(crate) secrets: Secrets,
}

#[derive(Default)]
pub(crate) struct ComposerPane {
    pub(crate) draft: Composer,
    pub(crate) menu: bool,
    pub(crate) models: Option<Vec<ModelOffer>>,
    pub(crate) scroll: ScrollHandle,
}

#[derive(Default)]
pub(crate) struct Secrets {
    pub(crate) typed: HashMap<(String, u64), String>,
    pub(crate) active: Option<(String, u64)>,
}

impl Secrets {
    pub(crate) fn typed(&self, card: &(String, u64)) -> &str {
        self.typed.get(card).map_or("", String::as_str)
    }
}

impl ChatPane {
    pub(crate) fn close_menus(&mut self) {
        self.composer.menu = false;
        self.composer.models = None;
        self.secrets.active = None;
    }

    pub(crate) fn showing(&mut self, thread: &str) -> Option<&mut Chat> {
        self.open.as_mut().filter(|c| c.thread == thread)
    }

    pub(crate) const fn ready(&self) -> bool {
        self.open.is_some() || self.new.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_the_menus_keeps_the_draft_and_the_typed_secret() {
        let card = ("t1".to_owned(), 4);
        let mut pane = ChatPane::default();
        pane.composer.draft.insert("hello");
        pane.composer.menu = true;
        pane.composer.models = Some(Vec::new());
        pane.secrets.typed.insert(card.clone(), "typed".to_owned());
        pane.secrets.active = Some(card.clone());
        pane.close_menus();
        assert_eq!(pane.composer.draft.text(), "hello");
        assert!(!pane.composer.menu && pane.composer.models.is_none());
        assert_eq!(pane.secrets.active, None);
        assert!(pane.secrets.typed.contains_key(&card));
    }

    #[test]
    fn a_new_chat_is_ready_to_type_in_but_shows_no_thread() {
        let mut pane = ChatPane::default();
        assert!(!pane.ready());
        pane.new = Some("scout".to_owned());
        assert!(pane.ready());
        assert!(pane.showing("t1").is_none());
    }
}
