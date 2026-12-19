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
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[tokio::test(flavor = "multi_thread")]
    async fn dropping_a_call_aborts_its_work() {
        let finished = Arc::new(AtomicBool::new(false));
        let call = run({
            let finished = finished.clone();
            async move {
                tokio::time::sleep(Duration::from_millis(200)).await;
                finished.store(true, Ordering::SeqCst);
                Ok(())
            }
        });
        assert!(
            tokio::time::timeout(Duration::from_millis(20), call)
                .await
                .is_err()
        );
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert!(!finished.load(Ordering::SeqCst));
    }

    #[test]
    fn a_blocked_listener_doesnt_stall_the_runtime() {
        // Block more listener calls than there are workers, then ask for more work.
        let blocked: Vec<_> = (0..4)
            .map(|_| {
                spawn(async { blocking(|| std::thread::sleep(Duration::from_millis(500))) })
                    .unwrap()
            })
            .collect();
        std::thread::sleep(Duration::from_millis(50));
        // Wall-clock, not a tokio timer: the timer stalls along with the workers.
        let asked = std::time::Instant::now();
        let rt = runtime().unwrap();
        assert_eq!(rt.block_on(spawn(async { 7 }).unwrap()).unwrap(), 7);
        assert!(
            asked.elapsed() < Duration::from_millis(250),
            "waited {:?} behind blocked listeners",
            asked.elapsed()
        );
        for b in blocked {
            rt.block_on(b).unwrap();
        }
    }
}
