use std::{
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::SystemTime,
};

use cooee_core::{Apns, ApnsEnv, write_private};
use p256::SecretKey;
use serde::{Deserialize, Serialize};

use super::worker::Queue;

/// A native device's APNs token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sub {
    /// The paired device it belongs to.
    #[serde(default)]
    pub device: String,
    /// The APNs device token, hex.
    pub endpoint: String,
    /// The token's APNs server.
    pub apns: ApnsEnv,
}

/// The APNs subscriptions of one data folder.
#[derive(Clone)]
pub struct Push {
    pub(super) data: PathBuf,
    pub(super) apns: Option<Apns>,
    pub(super) bearer: Arc<Mutex<Option<(u64, String)>>>,
    pub(super) subs: Cached<Vec<Sub>>,
    pub(super) p8: Cached<SecretKey>,
    pub(super) queue: Arc<Queue>,
}

pub(super) type Stamp = (u64, SystemTime, u64);

pub(super) type Cached<T> = Arc<Mutex<Option<(Stamp, T)>>>;

pub(super) fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.ino(), m.modified().ok()?, m.len()))
}

pub(super) static LOCK: Mutex<()> = Mutex::new(());

impl Push {
    /// The push state of data folder `data`.
    #[must_use]
    pub fn new(data: &Path) -> Self {
        Self {
            data: data.to_owned(),
            apns: None,
            bearer: Arc::default(),
            subs: Arc::default(),
            p8: Arc::default(),
            queue: Arc::default(),
        }
    }

    fn path(&self) -> PathBuf {
        self.data.join("push.json")
    }

    pub(super) fn load(&self) -> Vec<Sub> {
        let (path, mut cache) = (
            self.path(),
            self.subs.lock().unwrap_or_else(PoisonError::into_inner),
        );
        let at = stamp(&path);
        if let Some((was, subs)) = cache.as_ref()
            && Some(*was) == at
        {
            return subs.clone();
        }
        let stored: Vec<serde_json::Value> = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let n = stored.len();
        let subs: Vec<Sub> = (stored.into_iter())
            .filter_map(|s| serde_json::from_value(s).ok())
            .collect();
        if subs.len() < n {
            cooee_core::note!(
                "cooee: push: dropped {} browser subscription(s): alerts go by APNs only",
                n - subs.len()
            );
        }
        *cache = at.map(|at| (at, subs.clone()));
        subs
    }

    pub(super) fn store(&self, subs: &[Sub]) -> io::Result<()> {
        write_private(&self.path(), &serde_json::to_vec_pretty(subs)?)
    }

    pub(super) fn subscribe(&self, sub: Sub) -> io::Result<()> {
        let hex = sub.endpoint.bytes().all(|b| b.is_ascii_hexdigit());
        if !hex || !(32..=200).contains(&sub.endpoint.len()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the token must be the APNs device token, in hex",
            ));
        }
        let _g = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.load();
        all.retain(|s| s.endpoint != sub.endpoint);
        all.push(sub);
        self.store(&all)
    }

    /// Drops `device`'s token `endpoint`: whether it had it.
    pub(crate) fn unsubscribe(&self, device: &str, endpoint: &str) -> io::Result<bool> {
        let _g = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.load();
        let n = all.len();
        all.retain(|s| s.device != device || s.endpoint != endpoint);
        self.store(&all)?;
        Ok(all.len() < n)
    }

    /// `device`'s APNs tokens.
    #[must_use]
    pub fn endpoints(&self, device: &str) -> Vec<String> {
        let subs = self.load().into_iter().filter(|s| s.device == device);
        subs.map(|s| s.endpoint).collect()
    }
}
