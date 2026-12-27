use std::{
    collections::BTreeSet,
    path::Path,
    sync::{Mutex, PoisonError},
};

use cooee_proto::Retired;

/// Logs `key` of `file` as retired, once a process, when the file named it.
pub fn note_retired(retired: Retired, key: &str, file: &Path) {
    if retired.named() {
        note_once(&format!("{}: retired key `{key}` ignored", file.display()));
    }
}

/// Logs `line` the first time this process says it.
pub fn note_once(line: &str) {
    static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if seen.insert(line.to_owned()) {
        crate::note!("cooee: {line}");
    }
}
