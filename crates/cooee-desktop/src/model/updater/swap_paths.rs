//! Canonical installation path layout and advisory lock for atomic `.app` swaps.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::swap_fs::{
    current_effective_uid, reject_if_symlink, validate_regular_file_meta, verify_same_file_identity,
};
use super::verify::sha256_hex;

/// Durable lifecycle state of an `.app` swap transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SwapState {
    Swapping,
    AwaitingStartupAck,
    RollingBack,
    Committed,
}

/// Durable journal written next to the `.app` bundle during an update swap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SwapTransactionRecord {
    pub tx_id: String,
    pub owner_pid: u32,
    pub live_app: PathBuf,
    pub backup_app: PathBuf,
    pub staged_app: PathBuf,
    pub tag: String,
    pub state: SwapState,
    pub ack_token_sha256: String,
}

/// Generates a 64-char hex single-use token for startup acknowledgement verification.
#[must_use]
pub(crate) fn generate_ack_token(tx_id: &str) -> String {
    let mut seed = Vec::with_capacity(64);
    let mut random_buf = [0u8; 32];
    if let Ok(mut urandom) = File::open("/dev/urandom")
        && urandom.read_exact(&mut random_buf).is_ok()
    {
        seed.extend_from_slice(&random_buf);
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    seed.extend_from_slice(&nanos.to_le_bytes());
    seed.extend_from_slice(tx_id.as_bytes());
    seed.extend_from_slice(&next_seq().to_le_bytes());
    sha256_hex(&seed)
}

pub(crate) const LOCK_FILE_PREFIX: &str = ".cooee-update-";
pub(crate) const LOCK_FILE_SUFFIX: &str = ".lock";
pub(crate) const TX_FILE_PREFIX: &str = ".cooee-update-tx-";
pub(crate) const TX_FILE_SUFFIX: &str = ".json";
pub(crate) const ACK_FILE_PREFIX: &str = ".cooee-update-ack-";
pub(crate) const ACK_FILE_SUFFIX: &str = ".json";
pub(crate) const FAILED_DIR_PREFIX: &str = ".cooee-update-failed-";

static SWAP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Allocates a monotonic per-process sequence number for staging paths and temp files.
#[must_use]
pub(crate) fn next_seq() -> u64 {
    SWAP_SEQ.fetch_add(1, AtomicOrdering::Relaxed)
}

/// Allocates a fresh `<pid>-<seq>` transaction identifier for this process.
#[must_use]
pub(crate) fn next_tx_id() -> String {
    format!("{}-{}", std::process::id(), next_seq())
}

/// Parses a strict `<pid>-<seq>` transaction identifier with canonical decimal digits.
#[must_use]
pub(crate) fn parse_tx_id(raw: &str) -> Option<(u32, u64)> {
    let (pid_str, seq_str) = raw.split_once('-')?;
    if seq_str.contains('-') {
        return None;
    }
    let pid = pid_str.parse::<u32>().ok()?;
    let seq = seq_str.parse::<u64>().ok()?;
    (format!("{pid}-{seq}") == raw).then_some((pid, seq))
}

/// Verified canonical paths anchored to a single `.app` installation directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstallPaths {
    pub canonical_parent: PathBuf,
    pub live_name: String,
    pub canonical_live_app: PathBuf,
    pub lock_file: PathBuf,
}

impl InstallPaths {
    /// Validates `live_app` and resolves its canonical parent directory and installation paths.
    pub(crate) fn from_live_app(live_app: &Path) -> Result<Self, String> {
        let live_name = extract_app_bundle_name(live_app)?;
        let parent = live_app
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| {
                format!(
                    "cannot determine parent directory of {}",
                    live_app.display()
                )
            })?;
        let canonical_parent = fs::canonicalize(parent)
            .map_err(|e| format!("resolving parent directory {}: {e}", parent.display()))?;
        let parent_meta = fs::symlink_metadata(&canonical_parent).map_err(|e| {
            format!(
                "inspecting parent directory {}: {e}",
                canonical_parent.display()
            )
        })?;
        if !parent_meta.file_type().is_dir() {
            return Err(format!("{} is not a directory", canonical_parent.display()));
        }

        reject_if_symlink(live_app, "app bundle")?;
        let canonical_live_app = canonical_parent.join(&live_name);
        reject_if_symlink(&canonical_live_app, "app bundle")?;
        if let Ok(meta) = fs::symlink_metadata(&canonical_live_app)
            && !meta.file_type().is_dir()
        {
            return Err(format!(
                "{} is not a directory",
                canonical_live_app.display()
            ));
        }

        let lock_file =
            canonical_parent.join(format!("{LOCK_FILE_PREFIX}{live_name}{LOCK_FILE_SUFFIX}"));
        Ok(Self {
            canonical_parent,
            live_name,
            canonical_live_app,
            lock_file,
        })
    }

    #[must_use]
    pub(crate) fn expected_backup_path(&self, tx_id: &str) -> PathBuf {
        self.canonical_parent
            .join(format!(".{}.backup-{tx_id}", self.live_name))
    }

    #[must_use]
    pub(crate) fn expected_stage_dir(&self, tx_id: &str) -> PathBuf {
        self.canonical_parent.join(format!(".cooee-update-{tx_id}"))
    }

    #[must_use]
    pub(crate) fn expected_staged_app(&self, tx_id: &str) -> PathBuf {
        self.expected_stage_dir(tx_id).join(&self.live_name)
    }

    #[must_use]
    pub(crate) fn expected_tx_file(&self, tx_id: &str) -> PathBuf {
        self.canonical_parent
            .join(format!("{TX_FILE_PREFIX}{tx_id}{TX_FILE_SUFFIX}"))
    }

    #[must_use]
    pub(crate) fn expected_ack_file(&self, tx_id: &str) -> PathBuf {
        self.canonical_parent
            .join(format!("{ACK_FILE_PREFIX}{tx_id}{ACK_FILE_SUFFIX}"))
    }

    #[must_use]
    pub(crate) fn expected_failed_dir(&self, tx_id: &str) -> PathBuf {
        self.canonical_parent
            .join(format!("{FAILED_DIR_PREFIX}{tx_id}"))
    }
}

/// Exclusive cross-process OS advisory lock protecting one `.app` installation's swap state.
pub(crate) struct UpdateLock {
    file: File,
    uid: u32,
}

impl UpdateLock {
    /// Non-blockingly acquires the per-installation update lock.
    /// Returns `Ok(None)` when another process currently holds the lock.
    pub(crate) fn try_acquire(paths: &InstallPaths) -> Result<Option<Self>, String> {
        let expected_uid = current_effective_uid(&paths.canonical_parent)?;
        if let Ok(meta) = fs::symlink_metadata(&paths.lock_file) {
            validate_regular_file_meta(&paths.lock_file, &meta, expected_uid)?;
        }

        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let file = opts
            .open(&paths.lock_file)
            .map_err(|e| format!("opening update lock {}: {e}", paths.lock_file.display()))?;

        let opened_meta = file
            .metadata()
            .map_err(|e| format!("inspecting update lock {}: {e}", paths.lock_file.display()))?;
        let path_meta = fs::symlink_metadata(&paths.lock_file)
            .map_err(|e| format!("verifying update lock {}: {e}", paths.lock_file.display()))?;
        validate_regular_file_meta(&paths.lock_file, &path_meta, expected_uid)?;
        verify_same_file_identity(&paths.lock_file, &opened_meta, &path_meta)?;

        match file.try_lock() {
            Ok(()) => Ok(Some(Self {
                file,
                uid: expected_uid,
            })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(err)) => Err(format!(
                "acquiring update lock {}: {err}",
                paths.lock_file.display()
            )),
        }
    }

    #[must_use]
    pub(crate) const fn uid(&self) -> u32 {
        self.uid
    }
}

impl Drop for UpdateLock {
    fn drop(&mut self) {
        drop(self.file.unlock());
    }
}

fn extract_app_bundle_name(live_app: &Path) -> Result<String, String> {
    let mut comps = live_app.components();
    let Some(Component::Normal(name_os)) = comps.next_back() else {
        return Err(format!("invalid app bundle path: {}", live_app.display()));
    };
    let name = name_os
        .to_str()
        .ok_or_else(|| format!("non-UTF-8 app bundle name: {}", live_app.display()))?;
    let is_app = Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
    if !is_app || name.contains('/') || name.contains('\\') || name == ".app" {
        return Err(format!("invalid .app bundle name: {name}"));
    }
    Ok(name.to_owned())
}
