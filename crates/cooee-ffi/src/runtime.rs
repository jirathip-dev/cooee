//! The bridge's own tokio runtime: every request and stream runs on it, so Swift's `async` calls just await a
//! handle and never need a Rust executor of their own.
//!
//! A call's work is aborted when its awaiting future is dropped (Swift cancelled the task), so nothing it does
//! outlives the call. A stream's listener call runs in [`blocking`], so a Swift listener that blocks hands its
//! worker over instead of stalling every other request and stream.

use std::{future::Future, sync::OnceLock};

use tokio::runtime::{Builder, Runtime};
use tokio::task::{AbortHandle, JoinHandle};

use crate::FfiError;

fn runtime() -> Result<&'static Runtime, FfiError> {
    static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("cooee-ffi")
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|why| FfiError::Local { why: why.clone() })
}

/// Spawns `work` on the runtime.
pub(crate) fn spawn<F>(work: F) -> Result<JoinHandle<F::Output>, FfiError>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    Ok(runtime()?.spawn(work))
}

/// Aborts its task when dropped: the future awaiting it went away.
struct AbortOnDrop(AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Runs `work` on the runtime and awaits it from any executor (Swift's, a test's); dropping the returned future
/// aborts `work` at its next `.await`.
pub(crate) async fn run<T, F>(work: F) -> Result<T, FfiError>
where
    F: Future<Output = Result<T, FfiError>> + Send + 'static,
    T: Send + 'static,
{
    let handle = spawn(work)?;
    let _abort = AbortOnDrop(handle.abort_handle());
    handle
        .await
        .map_err(|e| FfiError::Local { why: e.to_string() })?
}

/// Runs `f`, which blocks (the GPU), on the runtime's blocking threads and awaits it from any executor: the caller's
/// thread never waits on it. Dropping the future stops waiting; `f` itself runs to the end.
pub(crate) async fn off_thread<T, F>(f: F) -> Result<T, FfiError>
where
    F: FnOnce() -> Result<T, FfiError> + Send + 'static,
    T: Send + 'static,
{
    run(async move {
        tokio::task::spawn_blocking(f)
            .await
            .map_err(|e| FfiError::Local { why: e.to_string() })?
    })
    .await
}

/// Runs `f`, which may block (a Swift listener), handing this runtime worker's other tasks to a fresh thread while it
/// does. Off the runtime it just runs `f`.
pub(crate) fn blocking<R>(f: impl FnOnce() -> R) -> R {
    tokio::task::block_in_place(f)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Condvar, Mutex, mpsc};
    use std::time::Duration;

    struct OnDrop(Option<tokio::sync::oneshot::Sender<()>>);

    impl Drop for OnDrop {
        fn drop(&mut self) {
            if let Some(tx) = self.0.take() {
                tx.send(()).ok();
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn dropping_a_call_aborts_its_work() {
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let (dropped_tx, dropped_rx) = tokio::sync::oneshot::channel();
        let finished = Arc::new(AtomicBool::new(false));
        let call = run({
            let finished = finished.clone();
            async move {
                let _guard = OnDrop(Some(dropped_tx));
                started_tx.send(()).ok();
                std::future::pending::<()>().await;
                finished.store(true, Ordering::SeqCst);
                Ok(())
            }
        });
        {
            let mut call = std::pin::pin!(call);
            tokio::select! {
                _ = &mut call => panic!("pending call finished"),
                res = started_rx => res.unwrap(),
            }
        }
        tokio::time::timeout(Duration::from_secs(5), dropped_rx)
            .await
            .unwrap()
            .unwrap();
        assert!(!finished.load(Ordering::SeqCst));
    }

    #[test]
    fn a_blocked_listener_doesnt_stall_the_runtime() {
        let (entered_tx, entered_rx) = mpsc::channel();
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        // Block more listener calls than there are workers, then ask for more work.
        let blocked: Vec<_> = (0..4)
            .map(|_| {
                let entered_tx = entered_tx.clone();
                let release = Arc::clone(&release);
                spawn(async move {
                    blocking(move || {
                        entered_tx.send(()).unwrap();
                        let (lock, cvar) = &*release;
                        let mut go = lock.lock().unwrap();
                        while !*go {
                            go = cvar.wait(go).unwrap();
                        }
                    });
                })
                .unwrap()
            })
            .collect();
        for _ in 0..4 {
            entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        let rt = runtime().unwrap();
        let (done_tx, done_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let val = rt.block_on(spawn(async { 7 }).unwrap()).unwrap();
            done_tx.send(val).unwrap();
        });
        assert_eq!(done_rx.recv_timeout(Duration::from_secs(5)).unwrap(), 7);
        *release.0.lock().unwrap() = true;
        release.1.notify_all();
        for b in blocked {
            rt.block_on(b).unwrap();
        }
    }
}
