//! How a server ends: Ctrl+C or `SIGTERM` for `cooee serve`, a [`Stop`] for one served in-process.

use std::{
    io,
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use cooee_core::Config;

/// Stops the [`serve_until`] it is given to (and its hooks listener); a stop before it
/// listens still counts.
#[derive(Clone, Default)]
pub struct Stop(Arc<(AtomicBool, tokio::sync::Notify)>);

impl Stop {
    /// Stops the server: it closes its listeners and drains as on `SIGTERM`.
    pub fn stop(&self) {
        self.0.0.store(true, Ordering::SeqCst);
        self.0.1.notify_waiters();
    }

    async fn stopped(&self) {
        loop {
            let told = self.0.1.notified();
            tokio::pin!(told);
            told.as_mut().enable();
            if self.0.0.load(Ordering::SeqCst) {
                return;
            }
            told.await;
        }
    }
}

/// [`serve`](crate::serve) inside this process until `stop` is stopped, for embedding and the in-process test harness: without
/// its process-wide parts (no panic hook, perf log, or Ctrl+C/`SIGTERM` handling); `/status` reads the last crash
/// from `crashes`.
pub fn serve_until(
    config: &Config,
    crashes: PathBuf,
    stop: &Stop,
    ready: impl FnOnce(SocketAddr),
) -> io::Result<()> {
    crate::serve::reachable(config)?;
    let data = config
        .data_dir()
        .ok_or_else(|| io::Error::other("no data folder: set `data` or HOME"))?;
    crate::serve::serve_with(config, (&data, crashes), Until::Stop(stop.clone()), ready)
}

/// What ends a server: Ctrl+C or `SIGTERM` (`cooee serve`), or a [`Stop`] (in-process).
#[derive(Clone)]
pub(crate) enum Until {
    Signal,
    Stop(Stop),
}

impl Until {
    pub(crate) async fn reached(self) {
        match self {
            Self::Signal => shutdown().await,
            Self::Stop(stop) => stop.stopped().await,
        }
    }
}

async fn shutdown() {
    let ctrl_c = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            cooee_core::note!("cooee: Ctrl+C: {e}");
            std::future::pending::<()>().await;
        }
    };
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut term) => {
                term.recv().await;
            }
            Err(e) => {
                cooee_core::note!("cooee: SIGTERM: {e}");
                std::future::pending::<()>().await;
            }
        }
    };
    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn a_stop_before_or_while_waiting_ends_every_waiter() {
        let early = Stop::default();
        early.stop();
        Until::Stop(early.clone()).reached().await;
        Until::Stop(early).reached().await;

        let stop = Stop::default();
        let (a, b) = (Until::Stop(stop.clone()), Until::Stop(stop.clone()));
        let waiting = tokio::spawn(async move { tokio::join!(a.reached(), b.reached()) });
        for _ in 0..16 {
            tokio::task::yield_now().await;
        }
        assert!(!waiting.is_finished(), "nothing stopped it yet");
        stop.stop();
        tokio::time::timeout(Duration::from_secs(5), waiting)
            .await
            .expect("both waiters end")
            .expect("no panic");
    }
}
