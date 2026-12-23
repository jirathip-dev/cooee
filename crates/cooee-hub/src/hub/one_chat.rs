use std::cmp::Reverse;

use cooee_core::{Thread, agents};

use super::{Hub, lock};

impl Hub {
    pub(super) fn one_chat_each(&self) {
        let Some(config) = self.config_dir() else {
            return;
        };
        let rows = self.list();
        let at = |id: &str| rows.iter().find(|r| r.id == id).and_then(|r| r.at);
        let metas: Vec<Thread> = self.all().iter().map(|l| lock(l).meta.clone()).collect();
        for a in agents::list(Some(config), &self.data) {
            let mut chats: Vec<&Thread> = metas
                .iter()
                .filter(|t| t.profile == a.id && t.persona_chat() && t.past.is_empty())
                .filter(|t| t.handed_by.is_empty() && t.routine.is_none())
                .collect();
            chats.sort_by_key(|t| (t.closed || t.archived, Reverse(at(&t.id))));
            let Some(main) = chats
                .first()
                .filter(|t| !t.closed && !t.archived)
                .map(|t| t.id.clone())
            else {
                continue;
            };
            for t in chats.iter().skip(1) {
                self.make_past(&t.id, &main);
            }
            if a.main != main
                && let Err(e) = agents::main_chat::set_main(config, &self.data, &a.id, &main)
            {
                cooee_core::note!("cooee: {}'s chat: {e}", a.id);
            }
        }
    }

    /// Closes and archives chat `id` as a past one of `chat`; its terminal is closed after the thread is let go, so a
    /// slow shed doesn't hold the thread.
    fn make_past(&self, id: &str, chat: &str) {
        let Ok(live) = self.entry(id) else {
            return;
        };
        let mut live = lock(&live);
        let open = (!live.meta.closed).then(|| live.meta.terminal.clone());
        (live.meta.closed, live.meta.archived) = (true, true);
        chat.clone_into(&mut live.meta.past);
        if let Err(e) = self.save(&live) {
            cooee_core::note!("cooee: {id}: {e}");
        }
        drop(live);
        if let Some(terminal) = open {
            self.discard(&terminal);
        }
    }
}
