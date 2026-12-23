use std::{
    collections::BTreeSet,
    path::Path,
    sync::{Mutex, PoisonError},
};

use cooee_proto::Retired;

/// Logs `key` of `file` as retired, once a process, when the file named it.
pub fn note_retired(retired: Retired, key: &str, file: &Path) {
    static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let line = format!("{}: retired key `{key}` ignored", file.display());
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if retired.named() && seen.insert(line.clone()) {
        crate::note!("cooee: {line}");
    }
}
