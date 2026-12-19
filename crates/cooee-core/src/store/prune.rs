use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

use rusqlite::{Connection, params};

use super::{
    Store, StoreError,
    archive::{DAY, month},
    error::{db_err, io_err},
    items::read,
};
use crate::{config::History, history, storage::Storage};

const MB: u64 = 1 << 20;

impl Store {
    /// How much each part of the store holds now.
    pub fn storage(&self) -> Result<Storage, StoreError> {
        self.writer.flush();
        let hot_items: i64 = self
            .db()
            .query_row("SELECT count(*) FROM items", [], |r| r.get(0))
            .map_err(db_err(&self.path))?;
        let wal = self.path.with_extension("db-wal");
        let hot_db_bytes = [&self.path, &wal]
            .iter()
            .filter_map(|p| p.metadata().ok())
            .map(|m| m.len())
            .sum();
        let months = self.months()?;
        let files: Vec<Upload> = self.uploads()?.into_iter().flat_map(|t| t.1).collect();
        Ok(Storage {
            hot_db_bytes,
            hot_items: u64::try_from(hot_items).unwrap_or(0),
            threads: self.ids()?.len(),
            archive_bytes: months.iter().map(|m| m.1).sum(),
            archives: months.len(),
            files_bytes: files.iter().map(|f| f.bytes).sum(),
            files: files.len(),
        })
    }

    pub(super) fn cap_archive(&self, now: u64, history: &History) -> Result<usize, StoreError> {
        let months = self.months()?;
        let before = history
            .archive_max_days
            .map(|d| month(now.saturating_sub(d.saturating_mul(DAY))));
        let cap = history.archive_max_mb.map(|mb| mb.saturating_mul(MB));
        let mut total: u64 = months.iter().map(|m| m.1).sum();
        let mut dropped = 0;
        for (m, bytes) in months {
            let old = before.as_ref().is_some_and(|b| m < *b);
            if !old && cap.is_none_or(|c| total <= c) {
                break;
            }
            self.db()
                .execute("DELETE FROM archived WHERE month = ?1", [&m])
                .map_err(db_err(&self.path))?;
            let path = self.month_path(&m);
            match fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(io_err(&path)(e));
                }
                _ => {}
            }
            total = total.saturating_sub(bytes);
            dropped += 1;
        }
        Ok(dropped)
    }

    pub(super) fn cap_files(&self, now: u64, history: &History) -> Result<usize, StoreError> {
        let threads = self.uploads()?;
        let ids: BTreeSet<String> = self.ids()?.into_iter().collect();
        let mut removed = 0;
        let mut kept = Vec::new();
        for (dir, files) in threads {
            let id = dir.file_name().map(|n| n.to_string_lossy().into_owned());
            // A new thread's uploads can land before its first save; only a day without one makes them orphans.
            let young = files.iter().any(|f| f.stamp.saturating_add(DAY) > now);
            if young || id.is_some_and(|id| ids.contains(&id)) {
                kept.extend(files);
                continue;
            }
            removed += files.len();
            fs::remove_dir_all(&dir).map_err(io_err(&dir))?;
        }
        let Some(cap) = history.files_max_mb.map(|mb| mb.saturating_mul(MB)) else {
            return Ok(removed);
        };
        kept.sort_by(|a, b| (a.stamp, &a.path).cmp(&(b.stamp, &b.path)));
        let mut total: u64 = kept.iter().map(|f| f.bytes).sum();
        for f in kept {
            if total <= cap {
                break;
            }
            fs::remove_file(&f.path).map_err(io_err(&f.path))?;
            total = total.saturating_sub(f.bytes);
            removed += 1;
        }
        Ok(removed)
    }

    fn months(&self) -> Result<Vec<(String, u64)>, StoreError> {
        let mut months = Vec::new();
        for path in children(&self.archive)? {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            let month = name
                .as_deref()
                .and_then(|n| n.strip_prefix("threads-")?.strip_suffix(".jsonl.zst"));
            if let Some(month) = month {
                let bytes = path.metadata().map_err(io_err(&path))?.len();
                months.push((month.to_owned(), bytes));
            }
        }
        months.sort();
        Ok(months)
    }

    fn uploads(&self) -> Result<Vec<(PathBuf, Vec<Upload>)>, StoreError> {
        let mut threads = Vec::new();
        for dir in children(&self.files)? {
            if !dir.is_dir() {
                continue;
            }
            let mut files = Vec::new();
            for path in children(&dir)? {
                let name = path
                    .file_name()
                    .map_or_default(|n| n.to_string_lossy().into_owned());
                let stamp = name
                    .split('-')
                    .next()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                let bytes = path.metadata().map_err(io_err(&path))?.len();
                files.push(Upload { path, stamp, bytes });
            }
            threads.push((dir, files));
        }
        Ok(threads)
    }
}

struct Upload {
    path: PathBuf,
    stamp: u64,
    bytes: u64,
}

fn children(dir: &Path) -> Result<Vec<PathBuf>, StoreError> {
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.map_err(io_err(dir))?,
    };
    entries
        .map(|e| e.map(|e| e.path()).map_err(io_err(dir)))
        .collect()
}

pub(super) fn free_pages(db: &Connection, n: u32) -> rusqlite::Result<()> {
    let mut q = db.prepare(&format!("PRAGMA incremental_vacuum({n})"))?;
    let mut rows = q.query([])?;
    while rows.next()?.is_some() {}
    Ok(())
}

/// `user_version` while `said` waits to be rebuilt after the move to incremental vacuum.
const REINDEX: i64 = 1;

pub(super) fn incremental(db: &Connection) -> rusqlite::Result<()> {
    let mode: i64 = db.pragma_query_value(None, "auto_vacuum", |r| r.get(0))?;
    if mode != 2 {
        // Marked before the VACUUM, which may renumber `items`' implicit rowids that `said` is keyed by: a stop before the reindex leaves the mark for the next open.
        db.pragma_update(None, "user_version", REINDEX)?;
        db.execute_batch("PRAGMA auto_vacuum = INCREMENTAL; VACUUM;")?;
    }
    let pending: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if pending == REINDEX {
        reindex(db)?;
    }
    Ok(())
}

/// Rebuilds `said` from `items`, so each search row points at its item again, and clears the mark in the same transaction.
fn reindex(db: &Connection) -> rusqlite::Result<()> {
    let tx = db.unchecked_transaction()?;
    tx.execute("DELETE FROM said", [])?;
    {
        let mut add = tx.prepare("INSERT INTO said (rowid, text) VALUES (?1, ?2)")?;
        let mut q = tx.prepare("SELECT rowid, body FROM items")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let (row, body): (i64, String) = (r.get(0)?, r.get(1)?);
            if let Some((_, text)) = read(&body).ok().as_ref().and_then(history::said) {
                add.execute(params![row, text.to_lowercase()])?;
            }
        }
    }
    tx.pragma_update(None, "user_version", 0)?;
    tx.commit()
}

#[cfg(test)]
mod tests;
