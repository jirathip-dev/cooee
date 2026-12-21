//! The hub's workers. Each holds the hub only weakly, taking it for one step at a time (the follower, for one shed
//! event), so a dropped hub (a test's, when the test ends) is freed with its files and connections while shed still
//! runs, and its workers stop.

use std::{
    sync::{Arc, Weak, mpsc::Receiver},
    thread,
    time::Duration,
};

use cooee_core::logins::Logins;

use super::{Hub, SURFACE_EVERY, TICK, now};

impl Hub {
    pub(super) fn start_workers(
        self: &Arc<Self>,
        next: Receiver<String>,
        unsent: Receiver<String>,
    ) {
        let worker = Arc::downgrade(self);
        thread::spawn(move || {
            for room in next {
                let Some(hub) = worker.upgrade() else { return };
                if let Err(e) = hub.take_turn(&room) {
                    cooee_core::note!("cooee: room {room}: {e}");
                }
            }
        });
        let flusher = Arc::downgrade(self);
        thread::spawn(move || {
            for id in unsent {
                let Some(hub) = flusher.upgrade() else { return };
                hub.flush_text(id);
            }
        });
        let follower = Arc::downgrade(self);
        thread::spawn(move || {
            let (mut last, mut said) = (None, String::new());
            while Self::follow(&follower, &mut last, &mut said) {
                cooee_core::clock::sleep(Duration::from_secs(1));
            }
        });
        every(self, SURFACE_EVERY, |hub| hub.surface(now()));
        let ticker = Arc::downgrade(self);
        thread::spawn(move || {
            if let Some(h) = ticker.upgrade() {
                h.refresh(now(), false);
            }
            cooee_core::clock::sleep(TICK);
            tick(&ticker);
        });
    }
}

impl Hub {
    /// Probes each stale agent's models now and then hourly, through `logins`' launches, until the hub or `logins`
    /// is dropped (a server stopped in-process: the test harness's), holding neither while it waits.
    pub(crate) fn probe_daily(self: &Arc<Self>, logins: &Arc<Logins>) {
        let (hub, logins) = (Arc::downgrade(self), Arc::downgrade(logins));
        thread::spawn(move || {
            while let (Some(daily), Some(signins)) = (hub.upgrade(), logins.upgrade()) {
                for (agent, account) in daily.stale(now()) {
                    let (_, launch) = signins.home(&agent, Some(&account));
                    if let Err(e) = daily.probe(&agent, &account, &launch) {
                        cooee_core::note!("cooee: models of {agent}: {e}");
                    }
                }
                drop((daily, signins));
                cooee_core::clock::sleep(Duration::from_hours(1));
            }
        });
    }
}

/// Runs `step` on `hub` now and then every `pause` after it returns, until the hub is dropped.
fn every(hub: &Arc<Hub>, pause: Duration, mut step: impl FnMut(&Hub) + Send + 'static) {
    let hub = Arc::downgrade(hub);
    thread::spawn(move || {
        while let Some(h) = hub.upgrade() {
            step(&h);
            drop(h);
            cooee_core::clock::sleep(pause);
        }
    });
}

fn tick(hub: &Weak<Hub>) {
    while let Some(h) = hub.upgrade() {
        h.refresh(now(), false);
        h.personas();
        h.watch(now());
        h.unload(now());
        drop(h);
        cooee_core::clock::sleep(TICK);
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        time::Duration,
    };

    use super::super::tests::{hub, hub_on, scratch};

    fn wait_for(mut cond: impl FnMut() -> bool + Send) -> bool {
        let (tx, rx) = mpsc::channel();
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                while !stop.load(Ordering::Relaxed) && !cond() {
                    std::thread::yield_now();
                }
                tx.send(()).ok();
            });
            let ok = rx.recv_timeout(Duration::from_secs(10)).is_ok();
            stop.store(true, Ordering::Relaxed);
            ok
        })
    }

    fn freed(hub: Arc<super::Hub>) -> bool {
        let weak = Arc::downgrade(&hub);
        drop(hub);
        wait_for(|| weak.upgrade().is_none()) && weak.upgrade().is_none()
    }

    #[test]
    fn a_dropped_hub_is_freed_with_its_files_and_its_workers_let_it_go() {
        let dir = scratch("workers-freed");
        assert!(freed(hub(&dir)));
        let server = shed_client::fake::Server::start().unwrap();
        let followed = hub_on(&dir, server.socket().parent().unwrap());
        let subscribed = || {
            server
                .seen()
                .iter()
                .any(|(m, _)| format!("{m:?}") == "Events")
        };
        assert!(wait_for(subscribed), "{:?}", server.seen());
        assert!(
            freed(followed),
            "freed while shed still runs and its events stream is open"
        );
        drop(server);
    }

    #[test]
    fn a_hub_probing_models_hourly_is_still_freed_when_dropped() {
        let dir = scratch("workers-probe-freed");
        let hub = hub(&dir);
        let logins = cooee_core::logins::Logins::new(
            cooee_core::Shed::new(Some(&dir.join("no-shed-dir"))),
            cooee_core::Providers::default(),
            &dir.join("data"),
        );
        hub.probe_daily(&logins);
        assert!(
            freed(hub),
            "the hourly model probe lets go of the hub between probes"
        );
    }
}
