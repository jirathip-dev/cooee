use std::{
    collections::BTreeMap,
    sync::{Mutex, PoisonError},
};

use rusqlite::{TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use super::{Store, StoreError, error::db_err, items::int};
use crate::{Body, Item, config::History, history, storage::Retained};

pub(super) const DAY: u64 = 86_400_000;
mod month;

pub(super) use month::month;
use month::{read_month, strings};

const MARK: &str = "\n… trimmed: the whole text is in the archive …\n";

struct Segment {
    thread: String,
    newest: u64,
    months: Vec<String>,
    items: usize,
}

#[derive(Serialize, Deserialize)]
struct Line {
    thread: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    whole: bool,
    item: Item,
}

static RETAIN: Mutex<()> = Mutex::new(());

const VACUUM_PAGES: u32 = 2048;

impl Store {
    /// Applies `history` at `now` (Unix ms): archives and trims items, caps the archive and the uploads, then frees at most 2048 pages of `cooee.db`.
    pub fn retain(&self, now: u64, history: &History) -> Result<Retained, StoreError> {
        let _one = RETAIN.lock().unwrap_or_else(PoisonError::into_inner);
        let items = self.archive_items(now, history)?;
        let archives = self.cap_archive(now, history)?;
        let files = self.cap_files(now, history)?;
        super::prune::free_pages(&self.db(), VACUUM_PAGES).map_err(db_err(&self.path))?;
        Ok(Retained {
            items,
            archives,
            files,
        })
    }

    fn archive_items(&self, now: u64, history: &History) -> Result<usize, StoreError> {
        let quiet = now.saturating_sub(history.hot_days.saturating_mul(DAY));
        let old = now.saturating_sub(history.trim_after_days.saturating_mul(DAY));
        let over = history.trim_over_kb.saturating_mul(1024);
        self.writer.flush();
        let mut db = self.db();
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_err(&self.path))?;
        let mut months: BTreeMap<String, Vec<Line>> = BTreeMap::new();
        let mut trims = Vec::new();
        let (moved, mut n) = self.ended_threads(&tx, quiet, &mut months)?;
        let segments = self.old_segments(&tx, quiet, &moved, &mut months)?;
        let long = self.lines(
            &tx,
            "SELECT thread, body FROM items WHERE kind = 'tool' AND at < ?1 AND length(body) > ?2",
            params![int(old), int(over)],
        )?;
        let gone = |l: &Line| {
            moved.iter().any(|m| m.0 == l.thread)
                || segments
                    .iter()
                    .any(|s| s.thread == l.thread && l.item.at < quiet && l.item.id < s.newest)
        };
        for line in long {
            if let Some(short) = trim(&line.item, usize::try_from(over).unwrap_or(usize::MAX))
                && !gone(&line)
            {
                trims.push((line.thread.clone(), short));
                let at = month(line.item.at);
                months.entry(at).or_default().push(Line {
                    whole: true,
                    ..line
                });
            }
        }
        for (month, lines) in &months {
            self.write_month(month, lines)?;
        }
        self.forget_moved(&tx, &moved)?;
        n += self.forget_segments(&tx, quiet, &segments)?;
        for (id, short) in &trims {
            super::items::put(&tx, &self.path, id, short)?;
        }
        tx.commit().map_err(db_err(&self.path))?;
        Ok(n + trims.len())
    }

    fn old_segments(
        &self,
        tx: &rusqlite::Connection,
        quiet: u64,
        moved: &[(String, String)],
        months: &mut BTreeMap<String, Vec<Line>>,
    ) -> Result<Vec<Segment>, StoreError> {
        let open = tx
            .prepare("SELECT thread, MAX(id) FROM items GROUP BY thread HAVING MIN(at) < ?1")
            .and_then(|mut q| {
                q.query_map(params![int(quiet)], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()
            })
            .map_err(db_err(&self.path))?;
        let mut segments = Vec::new();
        for (thread, newest) in open {
            if moved.iter().any(|m| m.0 == thread) {
                continue;
            }
            let filter = "thread = ?1 AND at < ?2 AND id < ?3 ORDER BY id";
            let items = self.bodies(tx, filter, params![thread, int(quiet), newest])?;
            let mut segment = Segment {
                thread,
                newest: u64::try_from(newest).unwrap_or(0),
                months: Vec::new(),
                items: items.len(),
            };
            for item in items {
                let at = month(item.at);
                if !segment.months.contains(&at) {
                    segment.months.push(at.clone());
                }
                months.entry(at).or_default().push(Line {
                    thread: segment.thread.clone(),
                    whole: false,
                    item,
                });
            }
            if segment.items > 0 {
                segments.push(segment);
            }
        }
        Ok(segments)
    }

    fn forget_segments(
        &self,
        tx: &rusqlite::Connection,
        quiet: u64,
        segments: &[Segment],
    ) -> Result<usize, StoreError> {
        let mut n = 0;
        for s in segments {
            let rows = "SELECT rowid FROM items WHERE thread = ?1 AND at < ?2 AND id < ?3";
            let at = params![s.thread, int(quiet), int(s.newest)];
            tx.execute(&format!("DELETE FROM said WHERE rowid IN ({rows})"), at)
                .and_then(|_| tx.execute(&format!("DELETE FROM items WHERE rowid IN ({rows})"), at))
                .map_err(db_err(&self.path))?;
            for month in &s.months {
                tx.execute(
                    "INSERT OR IGNORE INTO archived (thread, month) VALUES (?1, ?2)",
                    [&s.thread, month],
                )
                .map_err(db_err(&self.path))?;
            }
            n += s.items;
        }
        Ok(n)
    }

    fn ended_threads(
        &self,
        tx: &rusqlite::Connection,
        quiet: u64,
        months: &mut BTreeMap<String, Vec<Line>>,
    ) -> Result<(Vec<(String, String)>, usize), StoreError> {
        let (mut moved, mut n) = (Vec::new(), 0);
        let stale = strings(
            tx,
            "SELECT thread FROM items GROUP BY thread HAVING MAX(at) < ?1",
            params![int(quiet)],
        )
        .map_err(db_err(&self.path))?;
        for id in stale {
            let items = self.bodies(tx, "thread = ?1 ORDER BY id", params![id])?;
            let ended = items
                .last()
                .is_some_and(|i| matches!(i.body, Body::Ended { .. }));
            let Some(last) = items.iter().map(|i| i.at).max() else {
                continue;
            };
            if ended || self.load(&id).is_ok_and(|t| t.closed) {
                n += items.len();
                let lines = months.entry(month(last)).or_default();
                moved.push((id.clone(), month(last)));
                lines.extend(items.into_iter().map(|item| Line {
                    thread: id.clone(),
                    whole: false,
                    item,
                }));
            }
        }
        Ok((moved, n))
    }

    fn forget_moved(
        &self,
        tx: &rusqlite::Connection,
        moved: &[(String, String)],
    ) -> Result<(), StoreError> {
        for (id, month) in moved {
            tx.execute(
                "DELETE FROM said WHERE rowid IN (SELECT rowid FROM items WHERE thread = ?1)",
                [id],
            )
            .and_then(|_| tx.execute("DELETE FROM items WHERE thread = ?1", [id]))
            .and_then(|_| {
                tx.execute(
                    "INSERT OR IGNORE INTO archived (thread, month) VALUES (?1, ?2)",
                    [id, month],
                )
            })
            .map_err(db_err(&self.path))?;
        }
        Ok(())
    }

    /// Thread `id`'s items with their whole text: the hot store's, a trimmed tool item's from the archive.
    pub fn whole(&self, id: &str) -> Result<Vec<Item>, StoreError> {
        let mut items: BTreeMap<u64, Item> =
            self.items(id)?.into_iter().map(|i| (i.id, i)).collect();
        for line in self.archived(true)? {
            if line.thread == id {
                items.insert(line.item.id, line.item);
            }
        }
        Ok(items.into_values().collect())
    }

    pub(super) fn moved(
        &self,
        db: &rusqlite::Connection,
        id: &str,
    ) -> Result<Option<BTreeMap<u64, Item>>, StoreError> {
        let months = strings(
            db,
            "SELECT month FROM archived WHERE thread = ?1 ORDER BY month",
            params![id],
        )
        .map_err(db_err(&self.path))?;
        if months.is_empty() {
            return Ok(None);
        }
        let mut items = BTreeMap::new();
        for month in &months {
            for line in read_month(&self.month_path(month))? {
                if !line.whole && line.thread == id {
                    items.insert(line.item.id, line.item);
                }
            }
        }
        Ok(Some(items))
    }

    pub(super) fn archived_said(
        &self,
        words: &[String],
    ) -> Result<Vec<(String, Item)>, StoreError> {
        let mut found: Vec<(String, Item)> = self
            .archived(false)?
            .into_iter()
            .filter(|l| {
                history::said(&l.item).is_some_and(|(_, text)| {
                    let text = text.to_lowercase();
                    words.iter().all(|w| text.contains(w.as_str()))
                })
            })
            .map(|l| (l.thread, l.item))
            .collect();
        found.sort_by_key(|(_, i)| std::cmp::Reverse((i.at, i.id)));
        Ok(found)
    }
}

fn trim(item: &Item, over: usize) -> Option<Item> {
    let Body::Tool { subject: title, .. } = &item.body else {
        return None;
    };
    let keep = over / 4;
    let head = title.get(..title.floor_char_boundary(keep))?;
    let tail = title.get(title.ceil_char_boundary(title.len().saturating_sub(keep))..)?;
    let short = format!("{head}{MARK}{tail}");
    if title.len() <= over || short.len() >= title.len() {
        return None;
    }
    let mut item = item.clone();
    if let Body::Tool { subject: title, .. } = &mut item.body {
        *title = short;
    }
    Some(item)
}

#[cfg(test)]
mod tests;
