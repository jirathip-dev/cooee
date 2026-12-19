//! The paired devices of one data folder (`devices.json`, 0600, only hashes on disk): a 6-digit code, a new device's
//! request a paired one (or `cooee pair approve` on this Mac) answers by check word, and the passkeys that sign a device
//! back in and approve new ones.

use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};

mod keys;
mod pair;
#[cfg(test)]
mod tests;

use crate::bytes::hex;

const CODE_TTL: u64 = 10 * 60 * 1000;

const MISSES: u32 = 5;

/// One paired browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// The first 8 hex digits of its token's hash (an approved request's: its claim's): what `cooee devices rm` takes.
    pub id: String,
    /// What it is (`iPhone`, `Android`, `Mac`, …), from its user agent.
    pub label: String,
    /// SHA-256 of its token, hex.
    pub hash: String,
    /// When it paired, in Unix milliseconds.
    pub created: u64,
    /// When it was last seen (to the hour), in Unix milliseconds.
    pub used: u64,
    /// The device that approved its request, if one did.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct File {
    devices: Vec<Device>,
    code: Option<(String, u64)>,
    misses: u32,
    asks: Vec<Request>,
    passkeys: Vec<Credential>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Request {
    claim: String,
    word: String,
    label: String,
    at: u64,
    answer: Option<(bool, String)>,
}

/// The requests that may wait for an answer at once (another is refused until one is answered, cancelled or runs out).
pub(crate) const REQUESTS: usize = 4;

/// How long a request holds, in milliseconds.
pub(crate) const ASK_TTL: u64 = 5 * 60 * 1000;

/// What a new device's claim finds: its request gone (expired, cancelled or never made), still waiting, declined (by which device), or its token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    Gone,
    Waiting,
    Declined(String),
    Paired(String),
}

/// A new device's request as it stands, read without collecting it: `until` is in Unix milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(missing_docs, reason = "each variant names a state")]
pub enum Peek {
    Waiting { word: String, until: u64 },
    Approved { by: String },
    Declined { by: String },
    Gone,
}

/// An open request as paired devices see it: its id, check word, what asks and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asking {
    /// The first 8 hex digits of its claim's hash.
    pub id: String,
    /// The check word the new device shows.
    pub word: String,
    /// What the new device is, from its user agent.
    pub label: String,
    /// When it asked, in Unix milliseconds.
    pub at: u64,
}

/// A passkey that signs a device back in and approves new ones (`WebAuthn`, ES256): its credential id, public key and the device that made it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credential {
    /// The credential id, base64url.
    pub id: String,
    /// The uncompressed P-256 public key, base64url.
    pub key: String,
    /// The label of the device that made it.
    pub label: String,
    /// The id of the device that made it (the one it signed back in, after a sign-in).
    #[serde(default)]
    pub device: String,
    /// When it was made, in Unix milliseconds.
    pub created: u64,
    /// When it was last used, in Unix milliseconds (0: never).
    pub used: u64,
}

const WORDS: [[&str; 16]; 2] = [
    [
        "maple", "amber", "river", "cedar", "coral", "misty", "sunny", "quiet", "swift", "lucky",
        "olive", "frosty", "golden", "silver", "rusty", "velvet",
    ],
    [
        "otter", "heron", "panda", "lynx", "badger", "falcon", "gecko", "koala", "lemur", "moose",
        "owl", "puffin", "rabbit", "salmon", "tiger", "walrus",
    ],
];

fn six() -> io::Result<String> {
    let b: [u8; 4] = crate::random(4)?.try_into().unwrap_or_default();
    Ok(format!("{:06}", u32::from_be_bytes(b) % 1_000_000))
}

impl File {
    fn expire(&mut self, now: u64) {
        self.asks.retain(|r| r.at + ASK_TTL > now);
    }

    fn add(&mut self, token: &str, id: Option<String>, label: &str, now: u64) -> &mut Device {
        let hash = crate::sha256(token.as_bytes());
        self.devices.push_mut(Device {
            id: id.unwrap_or_else(|| hash[..8].to_owned()),
            label: label.to_owned(),
            hash,
            created: now,
            used: now,
            by: String::new(),
        })
    }
}

/// The paired devices of one data folder, parsed again only when the file changes (its mtime, size or inode).
pub struct Devices {
    path: PathBuf,
    cache: Mutex<Option<(Stamp, File)>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp(SystemTime, u64, u64);

impl Stamp {
    fn of(path: &Path) -> io::Result<Self> {
        let m = fs::metadata(path)?;
        Ok(Self(m.modified()?, m.len(), m.ino()))
    }
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// A short name for the device: the kind a native app sends (`Mac`), else read from a browser's `agent`.
#[must_use]
pub fn label(agent: &str) -> &'static str {
    [
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Android", "Android"),
        ("Macintosh", "Mac"),
        ("Windows", "Windows"),
        ("Linux", "Linux"),
    ]
    .into_iter()
    .find(|(k, v)| agent == *v || agent.contains(k))
    .map_or("browser", |(_, v)| v)
}

impl Devices {
    /// The devices kept in `data`.
    #[must_use]
    pub fn new(data: &Path) -> Self {
        Self {
            path: data.join("devices.json"),
            cache: Mutex::new(None),
        }
    }

    fn cached(&self) -> MutexGuard<'_, Option<(Stamp, File)>> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn load(&self) -> io::Result<File> {
        let stamp = match Stamp::of(&self.path) {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(File::default()),
            Err(e) => return Err(e),
        };
        if let Some((_, f)) = self.cached().as_ref().filter(|(at, _)| *at == stamp) {
            return Ok(f.clone());
        }
        let file: File =
            serde_json::from_slice(&fs::read(&self.path)?).map_err(io::Error::other)?;
        *self.cached() = Some((stamp, file.clone()));
        Ok(file)
    }

    fn save(&self, f: &File) -> io::Result<()> {
        crate::write_private(&self.path, &serde_json::to_vec_pretty(f)?)?;
        *self.cached() = Some((Stamp::of(&self.path)?, f.clone()));
        Ok(())
    }

    fn change<T>(&self, f: impl FnOnce(&mut File) -> io::Result<T>) -> io::Result<T> {
        let lock = crate::bytes::lock_file(&self.path)?;
        lock.lock()?;
        let mut file = self.load()?;
        let out = f(&mut file)?;
        self.save(&file)?;
        Ok(out)
    }
}
