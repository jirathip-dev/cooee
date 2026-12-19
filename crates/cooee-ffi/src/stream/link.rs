//! The connection state a stream last told its listener, so it hears only a change: an outage retried every 2s for
//! ten minutes is one `Reconnecting`, not three hundred.

use super::EventListener;
use crate::models::ConnectionState;

/// The state last reported (`Live` until a stream first goes down: a first connect isn't reported).
pub(super) struct Link(ConnectionState);

impl Link {
    pub(super) const fn new() -> Self {
        Self(ConnectionState::Live)
    }

    /// Whether it was live until now.
    pub(super) const fn is_live(&self) -> bool {
        matches!(self.0, ConnectionState::Live)
    }

    /// Tells `l` of `state` unless that's what it last heard.
    pub(super) fn set(&mut self, l: &dyn EventListener, state: ConnectionState) {
        if self.0 != state {
            self.0 = state;
            l.on_connection(state);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;
    use crate::{FfiError, StreamEvent};
    use std::sync::Mutex;

    #[derive(Default)]
    struct Heard(Mutex<Vec<ConnectionState>>);

    impl EventListener for Heard {
        fn on_event(&self, _: StreamEvent) {}
        fn on_connection(&self, state: ConnectionState) {
            self.0.lock().unwrap().push(state);
        }
        fn on_end(&self, _: Option<FfiError>) {}
    }

    #[test]
    fn only_a_change_is_reported() {
        use ConnectionState::{Live, Offline, Reconnecting};
        let heard = Heard::default();
        let mut link = Link::new();
        for state in [
            Live,
            Reconnecting,
            Reconnecting,
            Reconnecting,
            Offline,
            Offline,
            Live,
            Live,
        ] {
            link.set(&heard, state);
        }
        assert_eq!(*heard.0.lock().unwrap(), [Reconnecting, Offline, Live]);
        assert!(link.is_live());
    }
}
