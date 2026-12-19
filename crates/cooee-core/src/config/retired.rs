use std::{
    collections::BTreeSet,
    path::Path,
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Deserializer, de::IgnoredAny};

/// A retired key's value (#1037): read whatever it holds and ignored; set when the file named it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Retired(bool);

impl<'de> Deserialize<'de> for Retired {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        IgnoredAny::deserialize(d).map(|_| Self(true))
    }
}

impl Retired {
    /// Whether the file named the key.
    #[must_use]
    pub const fn named(self) -> bool {
        self.0
    }

    /// Logs `key` of `file` as retired, once a process, when the file named it.
    pub fn note(self, key: &str, file: &Path) {
        static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
        let line = format!("{}: retired key `{key}` ignored", file.display());
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        if self.0 && seen.insert(line.clone()) {
            crate::note!("cooee: {line}");
        }
    }
}
