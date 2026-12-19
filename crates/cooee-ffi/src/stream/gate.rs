//! The listener behind a cancel gate, checked before each listener call: aborting the task alone stops it only at its
//! next `.await`, after a chunk's events were all delivered.
//!
//! Closing never waits (like the legacy `Task.cancel()`): a listener that hops synchronously to the thread that is
//! cancelling would otherwise hang both. Once [`Gate::close`] returns no call that checks the gate afterwards starts;
//! one that passed its check on another thread just before may still start and finish (no lock is held across the
//! call, so a close never waits on one).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::EventListener;
use crate::models::ConnectionState;
use crate::{FfiError, StreamEvent};

/// A Swift listener and whether its subscription was cancelled.
pub(super) struct Gate {
    inner: Arc<dyn EventListener>,
    closed: AtomicBool,
}

impl Gate {
    pub(super) fn new(inner: Arc<dyn EventListener>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            closed: AtomicBool::new(false),
        })
    }

    /// Stops every listener call that checks the gate after this, without waiting for one in flight or one that
    /// just passed its check.
    pub(super) fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }

    /// Makes a listener call unless closed, letting it block without stalling the runtime.
    fn call(&self, f: impl FnOnce(&dyn EventListener)) {
        if !self.closed.load(Ordering::SeqCst) {
            crate::runtime::blocking(|| f(&*self.inner));
        }
    }
}

impl EventListener for Gate {
    fn on_event(&self, event: StreamEvent) {
        self.call(|l| l.on_event(event));
    }
    fn on_connection(&self, state: ConnectionState) {
        self.call(|l| l.on_connection(state));
    }
    fn on_end(&self, error: Option<FfiError>) {
        self.call(|l| l.on_end(error));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;
    use std::sync::{Mutex, PoisonError};
    use std::thread;
    use std::time::Duration;

    /// Counts calls; `on_event` cancels its own gate when one is set, `on_connection` panics.
    #[derive(Default)]
    struct Count(AtomicUsize, Mutex<Option<Arc<Gate>>>);

    impl EventListener for Count {
        fn on_event(&self, _: StreamEvent) {
            self.0.fetch_add(1, Ordering::SeqCst);
            if let Some(gate) = self
                .1
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                gate.close();
            }
        }
        #[allow(clippy::panic, reason = "a listener that panics")]
        fn on_connection(&self, _: ConnectionState) {
            panic!("listener panicked");
        }
        fn on_end(&self, _: Option<FfiError>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn nothing_reaches_the_listener_once_closed() {
        let count = Arc::new(Count::default());
        let gate = Gate::new(count.clone());
        gate.on_end(None);
        gate.close();
        gate.on_event(StreamEvent::Changed);
        gate.on_end(None);
        assert_eq!(count.0.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_listener_may_cancel_from_inside_a_call() {
        let count = Arc::new(Count::default());
        let gate = Gate::new(count.clone());
        *count.1.lock().unwrap_or_else(PoisonError::into_inner) = Some(gate.clone());
        gate.on_event(StreamEvent::Changed);
        gate.on_event(StreamEvent::Changed);
        assert_eq!(count.0.load(Ordering::SeqCst), 1);
        *count.1.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    #[test]
    fn a_panicking_listener_still_closes() {
        let count = Arc::new(Count::default());
        let gate = Gate::new(count.clone());
        let panicked =
            thread::scope(|s| s.spawn(|| gate.on_connection(ConnectionState::Live)).join());
        assert!(panicked.is_err());
        gate.close();
        gate.on_end(None);
        assert_eq!(count.0.load(Ordering::SeqCst), 0);
    }

    /// Its call waits until the thread that cancels answers (a `DispatchQueue.main.sync` hop).
    struct Hop(mpsc::Sender<()>, Mutex<mpsc::Receiver<()>>);

    impl EventListener for Hop {
        fn on_event(&self, _: StreamEvent) {
            self.0.send(()).unwrap();
            self.1.lock().unwrap().recv().unwrap();
        }
        fn on_connection(&self, _: ConnectionState) {}
        fn on_end(&self, _: Option<FfiError>) {}
    }

    #[test]
    fn closing_does_not_wait_on_a_call_blocked_on_the_closing_thread() {
        let (entered, in_call) = mpsc::channel();
        let (answer, answered) = mpsc::channel();
        let gate = Gate::new(Arc::new(Hop(entered, Mutex::new(answered))));
        let stream = thread::spawn({
            let gate = gate.clone();
            move || gate.on_event(StreamEvent::Changed)
        });
        in_call.recv_timeout(Duration::from_secs(5)).unwrap();
        let (closed, done) = mpsc::channel();
        let canceller = thread::spawn({
            let gate = gate.clone();
            move || {
                gate.close();
                closed.send(()).unwrap();
            }
        });
        let returned = done.recv_timeout(Duration::from_secs(5));
        answer.send(()).unwrap();
        stream.join().unwrap();
        canceller.join().unwrap();
        assert!(returned.is_ok(), "close waited on the call it blocks");
    }
}
