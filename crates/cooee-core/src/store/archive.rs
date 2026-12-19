use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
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

#[derive(Serialize, Deserialize)]
struct Line {
    thread: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    whole: bool,
    item: Item,
}

/// What one retain takes out of `cooee.db`, read from one snapshot so the month files are written holding no lock on it.
#[derive(Default)]
struct Plan {
    months: BTreeMap<String, Vec<Line>>,
    /// Rows to delete, each with the body it had when read: one changed since stays hot.
    gone: Vec<(String, u64, String)>,
    marks: BTreeSet<(String, String)>,
    /// Trimmed tool items, each with the body it replaces.
    trims: Vec<(String, Item, String)>,
}

impl Plan {
    fn take(&mut self, month: String, line: Line, body: String) {
        self.marks.insert((line.thread.clone(), month.clone()));
        self.gone.push((line.thread.clone(), line.item.id, body));
        self.months.entry(month).or_default().push(line);
    }
}

/// One retain at a time, and no [`Store::remove`] during one: both rewrite month files.
pub(super) static RETAIN: Mutex<()> = Mutex::new(());

const VACUUM_PAGES: u32 = 2048;

#[cfg(test)]
type Hook = Box<dyn Fn(&Store)>;

#[cfg(test)]
thread_local! {
    /// Runs after the month files are written and before `cooee.db` is changed.
    static MID: std::cell::RefCell<Option<Hook>> = std::cell::RefCell::new(None);
}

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

    /// Reads what to move, writes the month files without holding `db` or a write transaction, then deletes and trims in one short one.
    fn archive_items(&self, now: u64, history: &History) -> Result<usize, StoreError> {
        self.writer.flush();
        let plan = self.plan(now, history)?;
        for (month, lines) in &plan.months {
            self.write_month(month, lines)?;
        }
        #[cfg(test)]
        MID.with_borrow(|f| f.as_ref().map(|f| f(self)));
        self.apply(&plan)
    }

    fn plan(&self, now: u64, history: &History) -> Result<Plan, StoreError> {
        let quiet = now.saturating_sub(history.hot_days.saturating_mul(DAY));
        let old = now.saturating_sub(history.trim_after_days.saturating_mul(DAY));
        let over = history.trim_over_kb.saturating_mul(1024);
        let mut db = self.db();
        // A read transaction: every query below sees one snapshot.
        let tx = db.transaction().map_err(db_err(&self.path))?;
        let mut plan = Plan::default();
        let moved = self.ended_threads(&tx, quiet, &mut plan)?;
        self.old_segments(&tx, quiet, &moved, &mut plan)?;
        let long = self.lines(
            &tx,
            "SELECT thread, body FROM items WHERE kind = 'tool' AND at < ?1 AND length(CAST(body AS BLOB)) > ?2",
            params![int(old), int(over)],
        )?;
        drop(tx);
        drop(db);
        let gone: HashSet<(&str, u64)> = plan.gone.iter().map(|g| (g.0.as_str(), g.1)).collect();
        let mut trims = Vec::new();
        for (line, body) in long {
            if let Some(short) = trim(&line.item, usize::try_from(over).unwrap_or(usize::MAX))
                && !gone.contains(&(line.thread.as_str(), line.item.id))
            {
                trims.push((line.thread.clone(), short, body, line));
            }
        }
        for (thread, short, body, line) in trims {
            plan.trims.push((thread, short, body));
            plan.months
                .entry(month(line.item.at))
                .or_default()
                .push(Line {
                    whole: true,
                    ..line
                });
        }
        Ok(plan)
    }

    fn apply(&self, plan: &Plan) -> Result<usize, StoreError> {
        let mut db = self.db();
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_err(&self.path))?;
        let mut n = 0;
        let rows = "SELECT rowid FROM items WHERE thread = ?1 AND id = ?2 AND body = ?3";
        for (thread, id, body) in &plan.gone {
            let at = params![thread, int(*id), body];
            tx.execute(&format!("DELETE FROM said WHERE rowid IN ({rows})"), at)
                .and_then(|_| tx.execute(&format!("DELETE FROM items WHERE rowid IN ({rows})"), at))
                .map(|k| n += k)
                .map_err(db_err(&self.path))?;
        }
        for (thread, month) in &plan.marks {
            tx.execute(
                "INSERT OR IGNORE INTO archived (thread, month) VALUES (?1, ?2)",
                [thread, month],
            )
            .map_err(db_err(&self.path))?;
        }
        for (thread, short, body) in &plan.trims {
            let same = tx
                .query_row(
                    &format!("SELECT count(*) FROM ({rows})"),
                    params![thread, int(short.id), body],
                    |r| r.get::<_, i64>(0),
                )
                .map_err(db_err(&self.path))?;
            if same > 0 {
                super::items::put(&tx, &self.path, thread, short)?;
                n += 1;
            }
        }
        tx.commit().map_err(db_err(&self.path))?;
        Ok(n)
    }

    fn old_segments(
        &self,
        tx: &rusqlite::Connection,
        quiet: u64,
        moved: &[String],
        plan: &mut Plan,
    ) -> Result<(), StoreError> {
        let open = tx
            .prepare("SELECT thread, MAX(id) FROM items GROUP BY thread HAVING MIN(at) < ?1")
            .and_then(|mut q| {
                q.query_map(params![int(quiet)], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()
            })
            .map_err(db_err(&self.path))?;
        for (thread, newest) in open {
            if moved.contains(&thread) {
                continue;
            }
            let sql = "SELECT thread, body FROM items WHERE thread = ?1 AND at < ?2 AND id < ?3 ORDER BY id";
            for (line, body) in self.lines(tx, sql, params![thread, int(quiet), newest])? {
                plan.take(month(line.item.at), line, body);
            }
        }
        Ok(())
    }

    fn ended_threads(
        &self,
        tx: &rusqlite::Connection,
        quiet: u64,
        plan: &mut Plan,
    ) -> Result<Vec<String>, StoreError> {
        let mut moved = Vec::new();
        let stale = strings(
            tx,
            "SELECT thread FROM items GROUP BY thread HAVING MAX(at) < ?1",
            params![int(quiet)],
        )
        .map_err(db_err(&self.path))?;
        for id in stale {
            let sql = "SELECT thread, body FROM items WHERE thread = ?1 ORDER BY id";
            let rows = self.lines(tx, sql, params![id])?;
            let ended = rows
                .last()
                .is_some_and(|(l, _)| matches!(l.item.body, Body::Ended { .. }));
            let Some(last) = rows.iter().map(|(l, _)| l.item.at).max() else {
                continue;
            };
            if ended || self.load(&id).is_ok_and(|t| t.closed) {
                for (line, body) in rows {
                    plan.take(month(last), line, body);
                }
                moved.push(id);
            }
        }
        Ok(moved)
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

    /// The months thread `id` has items archived in: none when it was never archived.
    pub(super) fn archived_months(
        &self,
        db: &rusqlite::Connection,
        id: &str,
    ) -> Result<Vec<String>, StoreError> {
        let sql = "SELECT month FROM archived WHERE thread = ?1 ORDER BY month";
        strings(db, sql, params![id]).map_err(db_err(&self.path))
    }

    /// Thread `id`'s items in the month files `months`; read holding no lock on `cooee.db`.
    pub(super) fn moved(
        &self,
        months: &[String],
        id: &str,
    ) -> Result<BTreeMap<u64, Item>, StoreError> {
        let mut items = BTreeMap::new();
        for month in months {
            for line in read_month(&self.month_path(month))? {
                if !line.whole && line.thread == id {
                    items.insert(line.item.id, line.item);
                }
            }
        }
        Ok(items)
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
