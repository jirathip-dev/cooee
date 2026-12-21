use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::{
    StoreError, Thread,
    error::{db_err, io_err},
    items::put,
    writer::Writer,
};

/// The on-disk format version this build writes. A file with a newer one is refused, not guessed at.
pub(crate) const FORMAT: u32 = 2;

/// Production always uses `FULL` durability; unit tests skip physical disk `F_FULLFSYNC` flushes.
pub(super) const SYNC_PRAGMA: &str = if cfg!(test) {
    "PRAGMA synchronous = OFF;"
} else {
    "PRAGMA synchronous = FULL;"
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored<T> {
    format: u32,
    thread: T,
}

/// The thread store in one folder.
#[derive(Debug)]
pub struct Store {
    threads: PathBuf,
    pub(super) archive: PathBuf,
    pub(super) files: PathBuf,
    db: Mutex<Connection>,
    pub(super) path: PathBuf,
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    pub(super) writer: Writer,
}

impl Store {
    /// Opens the store in `dir`, creating `dir/threads/` and `dir/cooee.db` if needed, and imports any items files.
    pub fn open(dir: &Path) -> Result<Self, StoreError> {
        let threads = dir.join("threads");
        fs::create_dir_all(&threads).map_err(io_err(&threads))?;
        let path = dir.join("cooee.db");
        let db = Connection::open(&path).map_err(db_err(&path))?;
        // SQLite gives `-wal` and `-shm` the database file's mode.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(io_err(&path))?;
        db.busy_timeout(Duration::from_secs(10))
            .and_then(|()| db.execute_batch("PRAGMA auto_vacuum = INCREMENTAL;"))
            .and_then(|()| {
                db.pragma_update_and_check(None, "journal_mode", "wal", |r| r.get::<_, String>(0))
            })
            .and_then(|_| db.execute_batch(SYNC_PRAGMA))
            .and_then(|()| {
                db.execute_batch(
                    "CREATE TABLE IF NOT EXISTS items (thread TEXT NOT NULL, id INTEGER NOT NULL,
                         at INTEGER NOT NULL, kind TEXT NOT NULL, body TEXT NOT NULL, PRIMARY KEY (thread, id));
                     CREATE INDEX IF NOT EXISTS items_kind ON items (thread, kind, id);
                     CREATE VIRTUAL TABLE IF NOT EXISTS said USING fts5(text, tokenize = 'trigram');
                     CREATE TABLE IF NOT EXISTS archived (thread TEXT NOT NULL, month TEXT NOT NULL,
                         PRIMARY KEY (thread, month));",
                )
            })
            .and_then(|()| super::prune::incremental(&db))
            .map_err(db_err(&path))?;
        let writer = Writer::open(&path)?;
        let store = Self {
            threads,
            archive: dir.join("archive"),
            files: dir.join("files"),
            db: Mutex::new(db),
            path,
            locks: Mutex::default(),
            writer,
        };
        for entry in fs::read_dir(&store.threads).map_err(io_err(&store.threads))? {
            let file = entry.map_err(io_err(&store.threads))?.path();
            if file.extension().is_some_and(|e| e == "jsonl") {
                // One bad file is left in place for the user to look at; it must not stop the store opening.
                if let Err(e) = store.import(&file) {
                    crate::note!("skipped importing {}: {e}", file.display());
                }
            }
        }
        for id in store.ids()? {
            if let Err(e) = store.close_named(&id) {
                crate::note!("skipped thread {id}: {e}");
            }
        }
        Ok(store)
    }

    fn close_named(&self, id: &str) -> Result<(), StoreError> {
        let mut t = self.load(id)?;
        if t.workflow.named() && !t.closed {
            t.closed = true;
            t.archived = true;
            self.save(&t)?;
        }
        Ok(())
    }

    fn import(&self, file: &Path) -> Result<(), StoreError> {
        let id = file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let id = self
            .path(id)?
            .file_stem()
            .map_or_default(|s| s.to_string_lossy().into_owned());
        let bytes = fs::read(file).map_err(io_err(file))?;
        let mut db = self.db();
        let tx = db.transaction().map_err(db_err(&self.path))?;
        let lines: Vec<&[u8]> = bytes.split(|b| *b == b'\n').collect();
        for (n, l) in lines.iter().enumerate() {
            if l.trim_ascii().is_empty() {
                continue;
            }
            // Only a torn last line (a crash mid-append) is skipped; any other bad line refuses the import, keeping the file.
            match serde_json::from_slice(l) {
                Ok(item) => put(&tx, &self.path, &id, &item)?,
                Err(_) if n + 1 == lines.len() => {}
                Err(source) => {
                    return Err(StoreError::Parse {
                        path: file.to_owned(),
                        source,
                    });
                }
            }
        }
        tx.commit().map_err(db_err(&self.path))?;
        drop(db);
        let done = file.with_extension("jsonl.imported");
        fs::rename(file, &done).map_err(io_err(&done))?;
        crate::bytes::sync_dir(&self.threads).map_err(io_err(&self.threads))
    }

    /// The ids of every stored thread, sorted.
    pub fn ids(&self) -> Result<Vec<String>, StoreError> {
        let mut ids = Vec::new();
        for entry in fs::read_dir(&self.threads).map_err(io_err(&self.threads))? {
            let path = entry.map_err(io_err(&self.threads))?.path();
            if path.extension().is_some_and(|e| e == "json")
                && let Some(id) = path.file_stem().and_then(|s| s.to_str())
            {
                ids.push(id.to_owned());
            }
        }
        ids.sort();
        Ok(ids)
    }

    /// Reads thread `id`.
    pub fn load(&self, id: &str) -> Result<Thread, StoreError> {
        let path = self.path(id)?;
        let bytes = fs::read(&path).map_err(io_err(&path))?;
        let parse = |source| StoreError::Parse {
            path: path.clone(),
            source,
        };
        let Stored { format, .. } =
            serde_json::from_slice::<Stored<serde::de::IgnoredAny>>(&bytes).map_err(parse)?;
        if format > FORMAT {
            return Err(StoreError::Newer {
                path,
                found: format,
            });
        }
        Ok(serde_json::from_slice::<Stored<Thread>>(&bytes)
            .map_err(parse)?
            .thread)
    }

    /// Writes `thread` atomically, replacing any earlier version.
    pub fn save(&self, thread: &Thread) -> Result<(), StoreError> {
        let lock = self.lock(&thread.id);
        let _held = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let (tmp, path) = self.stage(thread)?;
        fs::rename(&tmp, &path).map_err(io_err(&path))?;
        crate::bytes::sync_dir(&self.threads).map_err(io_err(&self.threads))
    }

    fn stage(&self, thread: &Thread) -> Result<(PathBuf, PathBuf), StoreError> {
        let path = self.path(&thread.id)?;
        let mut bytes = serde_json::to_vec_pretty(&Stored {
            format: FORMAT,
            thread,
        })
        .map_err(|source| StoreError::Parse {
            path: path.clone(),
            source,
        })?;
        bytes.push(b'\n');
        let tmp = path.with_extension("json.tmp");
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(io_err(&tmp))?;
        file.write_all(&bytes)
            .and_then(|()| crate::bytes::sync_file(&file))
            .map_err(io_err(&tmp))?;
        Ok((tmp, path))
    }

    /// Removes everything of thread `id` (a start that never ran): items, archive lines and uploads; ones already gone are fine.
    pub fn remove(&self, id: &str) -> Result<(), StoreError> {
        let path = self.path(id)?;
        let _one = super::archive::RETAIN
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let lock = self.lock(id);
        let _held = lock.lock().unwrap_or_else(PoisonError::into_inner);
        self.writer.flush();
        self.forget_archived(id)?;
        let db = self.db();
        db.execute(
            "DELETE FROM said WHERE rowid IN (SELECT rowid FROM items WHERE thread = ?1)",
            [id],
        )
        .and_then(|_| db.execute("DELETE FROM items WHERE thread = ?1", [id]))
        .and_then(|_| db.execute("DELETE FROM archived WHERE thread = ?1", [id]))
        .map_err(db_err(&self.path))?;
        drop(db);
        let uploads = self.files.join(id);
        match fs::remove_dir_all(&uploads) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(io_err(&uploads)(e)),
            _ => {}
        }
        for file in [path.with_extension("jsonl.imported"), path] {
            match fs::remove_file(&file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(io_err(&file)(e)),
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock(&self, id: &str) -> Arc<Mutex<()>> {
        Arc::clone(
            self.locks
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(id.to_owned())
                .or_default(),
        )
    }

    pub(super) fn path(&self, id: &str) -> Result<PathBuf, StoreError> {
        let valid = (1..=64).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !valid {
            return Err(StoreError::InvalidId(id.to_owned()));
        }
        Ok(self.threads.join(format!("{id}.json")))
    }
}

#[cfg(test)]
pub(super) mod tests;
