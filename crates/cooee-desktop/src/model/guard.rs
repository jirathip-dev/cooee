/// Tracks monotonic request generations for chat navigation and home refreshes.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct NavGuard {
    open_epoch: u64,
    home_epoch: u64,
    active_thread: Option<String>,
}

impl NavGuard {
    pub(crate) fn begin_open(&mut self, id: &str) -> u64 {
        self.open_epoch = self.open_epoch.wrapping_add(1);
        self.active_thread = Some(id.to_owned());
        self.open_epoch
    }

    pub(crate) fn begin_new_chat(&mut self) -> u64 {
        self.open_epoch = self.open_epoch.wrapping_add(1);
        self.active_thread = None;
        self.open_epoch
    }

    pub(crate) fn reset(&mut self) {
        self.open_epoch = self.open_epoch.wrapping_add(1);
        self.home_epoch = self.home_epoch.wrapping_add(1);
        self.active_thread = None;
    }

    #[must_use]
    pub(crate) const fn open_ticket(&self) -> u64 {
        self.open_epoch
    }

    #[must_use]
    pub(crate) fn is_current_open(&self, ticket: u64) -> bool {
        self.open_epoch == ticket
    }

    #[must_use]
    pub(crate) fn accept_open(&self, ticket: u64, id: &str) -> bool {
        self.open_epoch == ticket && self.active_thread.as_deref() == Some(id)
    }

    #[must_use]
    pub(crate) fn accept_older(&self, ticket: u64, id: &str) -> bool {
        self.accept_open(ticket, id)
    }

    pub(crate) fn begin_home(&mut self) -> u64 {
        self.home_epoch = self.home_epoch.wrapping_add(1);
        self.home_epoch
    }

    #[must_use]
    pub(crate) fn accept_home(&self, ticket: u64) -> bool {
        self.home_epoch == ticket
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_chat_switch_rejects_stale_open_response_and_error() {
        let mut guard = NavGuard::default();
        let t_a = guard.begin_open("chat-a");
        let t_b = guard.begin_open("chat-b");

        assert!(guard.accept_open(t_b, "chat-b"));
        assert!(!guard.accept_open(t_a, "chat-a"));
        assert!(!guard.is_current_open(t_a));
        assert!(guard.is_current_open(t_b));
    }

    #[test]
    fn new_chat_cancels_in_flight_open_and_older_page() {
        let mut guard = NavGuard::default();
        let t_a = guard.begin_open("chat-a");
        let page_ticket = guard.open_ticket();
        assert!(guard.accept_older(page_ticket, "chat-a"));

        guard.begin_new_chat();
        assert!(!guard.accept_open(t_a, "chat-a"));
        assert!(!guard.accept_older(page_ticket, "chat-a"));
    }

    #[test]
    fn switching_chats_rejects_stale_older_page_from_previous_chat() {
        let mut guard = NavGuard::default();
        let _t_a = guard.begin_open("chat-a");
        let older_a = guard.open_ticket();

        let t_b = guard.begin_open("chat-b");
        assert!(guard.accept_open(t_b, "chat-b"));
        assert!(!guard.accept_older(older_a, "chat-a"));
        assert!(!guard.accept_older(t_b, "chat-a"));
        assert!(guard.accept_older(t_b, "chat-b"));
    }

    #[test]
    fn newer_home_refresh_invalidates_older_one_and_reset_invalidates_all() {
        let mut guard = NavGuard::default();
        let h1 = guard.begin_home();
        let h2 = guard.begin_home();
        assert!(!guard.accept_home(h1));
        assert!(guard.accept_home(h2));

        let t = guard.begin_open("chat-a");
        guard.reset();
        assert!(!guard.accept_home(h2));
        assert!(!guard.accept_open(t, "chat-a"));
    }
}
