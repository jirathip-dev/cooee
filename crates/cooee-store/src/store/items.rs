use std::path::Path;

use rusqlite::{Connection, Transaction, params};

use super::{Store, StoreError, error::db_err};
use crate::{Body, Item, history};

pub(super) const WAITS: &str =
    "CASE WHEN json_valid(body) THEN json_extract(body, '$.waits') = 1 END";

/// Where a [`Store::page`] read starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Last,
    Before(u64),
    After(u64),
}

impl Store {
    /// Stores `item` in thread `id`, replacing an earlier version of it, and waits until its batch is on disk.
    pub fn append(&self, id: &str, item: &Item) -> Result<(), StoreError> {
        self.path(id)?;
        self.writer.send(Some((id.to_owned(), item.clone())), true)
    }

    /// Hands `item` to the writer, which stores it with the next batch; a crash before that batch syncs loses it.
    pub fn queue(&self, id: &str, item: &Item) -> Result<(), StoreError> {
        self.path(id)?;
        self.writer.send(Some((id.to_owned(), item.clone())), false)
    }

    /// Waits until every queued item is on disk; call it before exiting on a signal, where `Drop` does not run.
    pub fn flush(&self) {
        self.writer.flush();
    }

    /// Thread `id`'s items, oldest first; none when it has none.
    pub fn items(&self, id: &str) -> Result<Vec<Item>, StoreError> {
        self.page(id, Page::Last, usize::MAX)
    }

    /// At most `n` of thread `id`'s items at `from`, oldest first.
    pub fn page(&self, id: &str, from: Page, n: usize) -> Result<Vec<Item>, StoreError> {
        self.path(id)?;
        self.writer.flush_thread(id);
        let db = self.db();
        let months = self.archived_months(&db, id)?;
        if !months.is_empty() {
            let hot = self.bodies(&db, "thread = ?1", params![id])?;
            drop(db);
            let mut all = self.moved(&months, id)?;
            all.extend(hot.into_iter().map(|i| (i.id, i)));
            let mut items: Vec<Item> = match from {
                Page::Last => all.into_values().rev().take(n).collect(),
                Page::Before(b) => all.range(..b).rev().take(n).map(|i| i.1.clone()).collect(),
                Page::After(a) => all.into_values().filter(|i| i.id > a).take(n).collect(),
            };
            if !matches!(from, Page::After(_)) {
                items.reverse();
            }
            return Ok(items);
        }
        let (sql, at) = match from {
            Page::Last => ("id < ?3 ORDER BY id DESC", i64::MAX),
            Page::Before(b) => ("id < ?3 ORDER BY id DESC", int(b)),
            Page::After(a) => ("id > ?3 ORDER BY id", int(a)),
        };
        let n = u64::try_from(n).map_or(i64::MAX, int);
        let rows = self.rows(
            &db,
            &format!("thread = ?1 AND {sql} LIMIT ?2"),
            params![id, n, at],
        )?;
        drop(db);
        let mut items = self.parse(&rows)?;
        if !matches!(from, Page::After(_)) {
            items.reverse();
        }
        Ok(items)
    }

    /// Thread `id`'s newest `n` items, how many are older, and its approvals with whatever else waits on the owner (#893); none if archived or unreadable.
    #[must_use]
    pub fn tail(&self, id: &str, n: usize) -> Option<(Vec<Item>, usize, Vec<Item>)> {
        let months = self.archived_months(&self.db(), id).ok()?;
        months.is_empty().then_some(())?;
        let items = self.page(id, Page::Last, n).ok()?;
        let db = self.db();
        let asks = self.asks(&db, id).ok()?;
        let count = "SELECT count(*) FROM items WHERE thread = ?1";
        let all: i64 = db.query_row(count, params![id], |r| r.get(0)).ok()?;
        let older = usize::try_from(all).ok()?.saturating_sub(items.len());
        Some((items, older, asks))
    }

    /// What thread `id`'s list row needs without reading it whole (#346): its approvals and whatever else waits on the owner, the owner's newest message and its newest item, oldest first, with how many items after `read` are not the owner's.
    pub fn glance(&self, id: &str, read: u64) -> Result<(Vec<Item>, usize), StoreError> {
        self.path(id)?;
        self.writer.flush_thread(id);
        let db = self.db();
        if !self.archived_months(&db, id)?.is_empty() {
            drop(db);
            let items = self.items(id)?;
            let after = items.iter().filter(|i| i.id > read);
            let unseen = after
                .filter(|i| !matches!(i.body, Body::You { .. }))
                .count();
            return Ok((items, unseen));
        }
        let mut items = self.asks(&db, id)?;
        for filter in [
            "kind = 'you' ORDER BY id DESC LIMIT 1",
            "1 ORDER BY id DESC LIMIT 1",
        ] {
            items.extend(self.bodies(&db, &format!("thread = ?1 AND {filter}"), params![id])?);
        }
        items.sort_by_key(|i| i.id);
        items.dedup_by_key(|i| i.id);
        let unseen: i64 = db
            .prepare_cached(
                "SELECT (SELECT count(*) FROM items WHERE thread = ?1 AND id > ?2)
                 - (SELECT count(*) FROM items WHERE thread = ?1 AND kind = 'you' AND id > ?2)",
            )
            .and_then(|mut q| q.query_row(params![id, int(read)], |r| r.get(0)))
            .map_err(db_err(&self.path))?;
        Ok((items, usize::try_from(unseen).unwrap_or(0)))
    }

    fn asks(&self, db: &Connection, id: &str) -> Result<Vec<Item>, StoreError> {
        let mut asks = Vec::new();
        for filter in ["kind = 'approval'", WAITS] {
            asks.extend(self.bodies(db, &format!("thread = ?1 AND {filter}"), params![id])?);
        }
        asks.sort_by_key(|i| i.id);
        asks.dedup_by_key(|i| i.id);
        Ok(asks)
    }

    pub(super) fn bodies<P: rusqlite::Params>(
        &self,
        db: &Connection,
        filter: &str,
        params: P,
    ) -> Result<Vec<Item>, StoreError> {
        self.parse(&self.rows(db, filter, params)?)
    }

    fn rows<P: rusqlite::Params>(
        &self,
        db: &Connection,
        filter: &str,
        params: P,
    ) -> Result<Vec<String>, StoreError> {
        db.prepare_cached(&format!("SELECT body FROM items WHERE {filter}"))
            .and_then(|mut q| {
                q.query_map(params, |r| r.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(db_err(&self.path))
    }

    fn parse(&self, rows: &[String]) -> Result<Vec<Item>, StoreError> {
        rows.iter()
            .map(|body| read(body))
            .collect::<Result<Vec<Item>, _>>()
            .map_err(|source| StoreError::Parse {
                path: self.path.clone(),
                source,
            })
    }

    /// The items whose message text holds every one of `words` (lowercase), newest first and then the archive's, with their thread, until `each` says stop.
    pub fn said(
        &self,
        words: &[String],
        mut each: impl FnMut(&str, &Item) -> bool,
    ) -> Result<(), StoreError> {
        let like = " AND said.text LIKE ? ESCAPE '\\'".repeat(words.len());
        let sql = format!(
            "SELECT items.thread, items.body FROM said JOIN items ON items.rowid = said.rowid
             WHERE 1 {like} ORDER BY items.at DESC, items.id DESC"
        );
        self.writer.flush();
        let db = self.db();
        let mut q = db.prepare(&sql).map_err(db_err(&self.path))?;
        let patterns = words.iter().map(|w| format!("%{}%", like_escaped(w)));
        let mut rows = q
            .query(rusqlite::params_from_iter(patterns))
            .map_err(db_err(&self.path))?;
        while let Some(row) = rows.next().map_err(db_err(&self.path))? {
            let (thread, body) = row
                .get::<_, String>(0)
                .and_then(|t| row.get::<_, String>(1).map(|b| (t, b)))
                .map_err(db_err(&self.path))?;
            if let Ok(item) = read(&body)
                && !each(&thread, &item)
            {
                return Ok(());
            }
        }
        drop(rows);
        drop(q);
        drop(db);
        for (thread, item) in self.archived_said(words)? {
            if !each(&thread, &item) {
                break;
            }
        }
        Ok(())
    }
}

pub(super) fn read(body: &str) -> serde_json::Result<Item> {
    let mut v: serde_json::Value = serde_json::from_str(body)?;
    let posted = v.get("kind").and_then(serde_json::Value::as_str) == Some("approval")
        && v.get("plugin").is_some_and(|p| !p.is_null());
    if let Some(o) = v.as_object_mut().filter(|_| posted) {
        let text = o.get("line").or_else(|| o.get("tool")).cloned();
        o.retain(|k, _| ["id", "at", "seq", "speaker"].contains(&k.as_str()));
        o.insert("kind".to_owned(), "note".into());
        o.insert("text".to_owned(), text.unwrap_or_default());
    }
    serde_json::from_value(v)
}

pub(super) fn put(tx: &Transaction, path: &Path, id: &str, item: &Item) -> Result<(), StoreError> {
    let body = serde_json::to_value(item).map_err(|source| StoreError::Parse {
        path: path.to_owned(),
        source,
    })?;
    let kind = body
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    let row: i64 = tx
        .query_row(
            "INSERT INTO items (thread, id, at, kind, body) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (thread, id) DO UPDATE SET at = excluded.at, kind = excluded.kind, body = excluded.body
             RETURNING rowid",
            params![id, int(item.id), int(item.at), kind, body.to_string()],
            |r| r.get(0),
        )
        .and_then(|row| tx.execute("DELETE FROM said WHERE rowid = ?1", [row]).map(|_| row))
        .map_err(db_err(path))?;
    if let Some((_, text)) = history::said(item) {
        tx.execute(
            "INSERT INTO said (rowid, text) VALUES (?1, ?2)",
            params![row, text.to_lowercase()],
        )
        .map_err(db_err(path))?;
    }
    Ok(())
}

fn like_escaped(w: &str) -> String {
    w.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub(super) fn int(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

#[cfg(test)]
pub(super) mod tests;
