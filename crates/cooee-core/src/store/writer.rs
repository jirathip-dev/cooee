use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    slice,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use rusqlite::Connection;

use super::{StoreError, error::db_err, items::put};
use crate::Item;

/// How long the writer waits between fire-and-forget (`queue`) writes before syncing; waiting
/// jobs (`append` / `flush`) bypass this immediately.
const COALESCE: Duration = Duration::from_millis(10);
/// Cap on coalesce waits per batch so a slow trickle still flushes promptly without a clock read.
const MAX_WAITS: u8 = 8;
/// Upper bound on jobs collected into one transaction so memory stays bounded under load.
const MAX_BATCH: usize = 512;

type Done = mpsc::Sender<Result<(), StoreError>>;
type Pending = Arc<Mutex<HashMap<String, usize>>>;

#[derive(Debug)]
struct Job {
    write: Option<(String, Item)>,
    done: Option<Done>,
}

#[derive(Debug)]
pub(super) struct Writer {
    jobs: mpsc::Sender<Job>,
    path: PathBuf,
    pending: Pending,
    #[cfg(test)]
    commits: Arc<AtomicU64>,
}

impl Writer {
    pub(super) fn open(path: &Path) -> Result<Self, StoreError> {
        let db = Connection::open(path).map_err(db_err(path))?;
        db.busy_timeout(Duration::from_secs(10))
            .and_then(|()| db.execute_batch("PRAGMA synchronous = FULL;"))
            .map_err(db_err(path))?;
        let (jobs, next) = mpsc::channel();
        let commits = Arc::new(AtomicU64::new(0));
        let counted = Arc::clone(&commits);
        let at = path.to_owned();
        let pending = Pending::default();
        let queued = Arc::clone(&pending);
        thread::spawn(move || run(db, &at, &next, &counted, &queued));
        Ok(Self {
            jobs,
            path: path.to_owned(),
            pending,
            #[cfg(test)]
            commits,
        })
    }

    pub(super) fn send(&self, write: Option<(String, Item)>, wait: bool) -> Result<(), StoreError> {
        let (done, got) = if wait {
            let (tx, rx) = mpsc::channel();
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        let job = Job { write, done };
        let stopped = || StoreError::Io {
            path: self.path.clone(),
            source: io::Error::other("the store's writer stopped"),
        };
        let id = job.write.as_ref().map(|w| w.0.clone());
        if let Some(id) = &id {
            *lock(&self.pending).entry(id.clone()).or_default() += 1;
        }
        if self.jobs.send(job).is_err() {
            // Nothing will store it, so a later read must not wait on it.
            if let Some(id) = id
                && let Some(n) = lock(&self.pending).get_mut(&id)
            {
                *n = n.saturating_sub(1);
            }
            return Err(stopped());
        }
        if let Some(got) = got {
            return got.recv().map_err(|_| stopped())?;
        }
        Ok(())
    }

    pub(super) fn flush(&self) {
        self.send(None, true).ok();
    }

    pub(super) fn flush_thread(&self, id: &str) {
        if lock(&self.pending).get(id).is_some_and(|n| *n > 0) {
            self.flush();
        }
    }
}

impl Drop for Writer {
    /// Stores every queued item before the store goes, so a clean shutdown keeps them.
    fn drop(&mut self) {
        self.flush();
    }
}

fn lock(pending: &Pending) -> std::sync::MutexGuard<'_, HashMap<String, usize>> {
    pending.lock().unwrap_or_else(PoisonError::into_inner)
}

fn batch(first: Job, next: &mpsc::Receiver<Job>, wait: Duration) -> Vec<Job> {
    let mut waiting = first.done.is_some();
    let mut jobs = vec![first];
    let mut waits = 0u8;
    loop {
        for job in next.try_iter() {
            waiting |= job.done.is_some();
            jobs.push(job);
            if jobs.len() >= MAX_BATCH {
                return jobs;
            }
        }
        if waiting || waits >= MAX_WAITS {
            return jobs;
        }
        waits += 1;
        match next.recv_timeout(wait) {
            Ok(job) => {
                waiting |= job.done.is_some();
                jobs.push(job);
                if jobs.len() >= MAX_BATCH {
                    return jobs;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout | mpsc::RecvTimeoutError::Disconnected) => {
                return jobs;
            }
        }
    }
}

fn run(
    mut db: Connection,
    path: &Path,
    next: &mpsc::Receiver<Job>,
    commits: &AtomicU64,
    pending: &Pending,
) {
    while let Ok(first) = next.recv() {
        let jobs = batch(first, next, COALESCE);
        let writes: Vec<&(String, Item)> = jobs.iter().filter_map(|j| j.write.as_ref()).collect();
        let done = |writes: &[&(String, Item)]| {
            let mut pending = lock(pending);
            for (id, _) in writes {
                if let Some(n) = pending.get_mut(id) {
                    *n = n.saturating_sub(1);
                }
            }
        };
        if writes.is_empty() || commit(&mut db, path, &writes, commits).is_ok() {
            done(&writes);
            for done in jobs.iter().filter_map(|j| j.done.as_ref()) {
                done.send(Ok(())).ok();
            }
            continue;
        }
        for job in &jobs {
            let r = job.write.as_ref().map_or(Ok(()), |w| {
                let r = commit(&mut db, path, slice::from_ref(&w), commits);
                done(slice::from_ref(&w));
                r
            });
            if let Some(done) = &job.done {
                done.send(r).ok();
            } else if let Err(e) = r {
                crate::note!("cooee: {e}");
            }
        }
    }
}

fn commit(
    db: &mut Connection,
    path: &Path,
    writes: &[&(String, Item)],
    commits: &AtomicU64,
) -> Result<(), StoreError> {
    let tx = db.transaction().map_err(db_err(path))?;
    for (id, item) in writes {
        put(&tx, path, id, item)?;
    }
    tx.commit().map_err(db_err(path))?;
    commits.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests;
