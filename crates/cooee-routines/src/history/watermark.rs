//! Where each routine stands in a persona's history (#219, #498): the routines' and the heartbeat's watermarks.

use std::{
    collections::BTreeMap,
    fs, io,
    path::Path,
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};

use crate::routines::{Paused, Streak, Tally};

static MARKS: Mutex<()> = Mutex::new(());

/// Where a routine stands in a persona's history (#219, the heartbeat's too): the newest line read and the newest due time run, in Unix ms.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watermark {
    /// The newest transcript line read.
    pub line: u64,
    /// The newest due time run (0: none seen yet).
    pub due: u64,
    /// What its routine did on its last local day (#690).
    #[serde(skip_serializing_if = "Tally::is_empty")]
    pub today: Tally,
    /// The heartbeat's last run (#498).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<Beat>,
    /// Why the heartbeat doesn't run, if it paused or was stopped (#897).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused: Option<Paused>,
    /// The heartbeat's failed and unread runs in a row (#897).
    #[serde(skip_serializing_if = "Streak::is_empty")]
    pub streak: Streak,
}

/// A heartbeat run (#498): when it started, what it read and why it stayed silent (empty: it pushed, or runs).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Beat {
    /// Its start, Unix ms.
    pub at: u64,
    /// Its thread's `random_id`.
    pub run: String,
    /// What it read.
    pub read: String,
    /// Why it stayed silent.
    pub why: String,
    /// It pushed.
    pub pushed: bool,
    /// Its thread, once started (#897).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub thread: String,
}

/// Watermark `key` of `<data>/watermarks.json` changed by `f`, one change at a time, written when it changed (and dropped when back to the default): what `f` returns.
pub fn watermark<T>(data: &Path, key: &str, f: impl FnOnce(&mut Watermark) -> T) -> io::Result<T> {
    let _held = MARKS.lock().unwrap_or_else(PoisonError::into_inner);
    let path = data.join("watermarks.json");
    let mut all: BTreeMap<String, Watermark> = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => return Err(e),
    };
    let was = all.get(key).cloned().unwrap_or_default();
    let mut w = was.clone();
    let out = f(&mut w);
    if w != was {
        if w == Watermark::default() {
            all.remove(key);
        } else {
            all.insert(key.to_owned(), w);
        }
        crate::write_private(&path, &serde_json::to_vec_pretty(&all)?)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_watermark_changes_only_its_key_and_is_kept() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-marks-{}", std::process::id())),
        );
        fs::create_dir_all(&dir).unwrap();
        watermark(&dir, "a", |w| w.line = 5).unwrap();
        let got = watermark(&dir, "b", |w| w.clone()).unwrap();
        assert_eq!(got, Watermark::default());
        assert_eq!(watermark(&dir, "a", |w| w.line).unwrap(), 5);
        fs::remove_dir_all(&dir).unwrap();
    }
}
