//! Startup acknowledgement and crash-recovery routines for interrupted `.app` swaps.

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::swap::{SwapState, SwapTransactionRecord, UPDATE_ACK_TOKEN_ENV, UPDATE_TX_ID_ENV};
use super::swap_fs::{
    current_effective_uid, remove_verified_backup_dir, remove_verified_file,
    verify_app_bundle_contents, verify_dir_owned, verify_regular_file_owned,
    write_json_atomic_private,
};
use super::swap_paths::{InstallPaths, TX_FILE_PREFIX, TX_FILE_SUFFIX, UpdateLock, parse_tx_id};
use super::verify::sha256_hex;

const SHA256_HEX_LEN: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SwapAckRecord {
    tx_id: String,
    ack_token: String,
    ack_pid: u32,
}

/// Checks environment variables set by `open -n --env` and writes the verified startup
/// acknowledgement file for `live_app` when launched as a pending update replacement.
pub(crate) fn acknowledge_startup_if_pending(live_app: &Path) -> Result<bool, String> {
    let Ok(tx_id) = std::env::var(UPDATE_TX_ID_ENV) else {
        return Ok(false);
    };
    let Ok(ack_token) = std::env::var(UPDATE_ACK_TOKEN_ENV) else {
        return Ok(false);
    };
    let tx_id = tx_id.trim();
    let ack_token = ack_token.trim();
    if tx_id.is_empty() || ack_token.is_empty() {
        return Ok(false);
    }
    acknowledge_pending_update(live_app, tx_id, ack_token)
}

/// Validates a pending [`SwapState::AwaitingStartupAck`] transaction belonging to `live_app`
/// and writes the single-use startup acknowledgement file so the installer may commit.
pub(crate) fn acknowledge_pending_update(
    live_app: &Path,
    tx_id: &str,
    ack_token: &str,
) -> Result<bool, String> {
    if parse_tx_id(tx_id).is_none() || ack_token.trim().is_empty() {
        return Ok(false);
    }
    let paths = InstallPaths::from_live_app(live_app)?;
    let expected_uid = current_effective_uid(&paths.canonical_parent)?;
    let tx_file = paths.expected_tx_file(tx_id);
    let Some(tx_name) = tx_file.file_name().and_then(OsStr::to_str) else {
        return Ok(false);
    };
    if verify_regular_file_owned(&tx_file, expected_uid).is_err() {
        return Ok(false);
    }
    let bytes = fs::read(&tx_file).map_err(|e| format!("reading {}: {e}", tx_file.display()))?;
    let Ok(record) = serde_json::from_slice::<SwapTransactionRecord>(&bytes) else {
        return Ok(false);
    };
    if validate_tx_record(&paths, tx_name, &record).is_err()
        || record.state != SwapState::AwaitingStartupAck
        || sha256_hex(ack_token.as_bytes()) != record.ack_token_sha256
    {
        return Ok(false);
    }
    let ack = SwapAckRecord {
        tx_id: tx_id.to_owned(),
        ack_token: ack_token.to_owned(),
        ack_pid: std::process::id(),
    };
    let ack_file = paths.expected_ack_file(tx_id);
    write_json_atomic_private(&ack_file, &ack, expected_uid)?;
    Ok(true)
}

/// Acquires the update lock if free and recovers any interrupted swap journals for `live_app`.
pub(crate) fn recover_interrupted_swaps(live_app: &Path) -> Result<usize, String> {
    let paths = InstallPaths::from_live_app(live_app)?;
    let Some(lock) = UpdateLock::try_acquire(&paths)? else {
        return Ok(0);
    };
    recover_interrupted_swaps_locked(&paths, lock.uid())
}

/// Recovers any interrupted swap transactions while the caller holds [`UpdateLock`].
pub(crate) fn recover_interrupted_swaps_locked(
    paths: &InstallPaths,
    expected_uid: u32,
) -> Result<usize, String> {
    let entries = fs::read_dir(&paths.canonical_parent)
        .map_err(|e| format!("reading {}: {e}", paths.canonical_parent.display()))?;
    let mut recovered = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.starts_with(TX_FILE_PREFIX) || !name_str.ends_with(TX_FILE_SUFFIX) {
            continue;
        }
        let path = entry.path();
        if verify_regular_file_owned(&path, expected_uid).is_err() {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Ok(record) = serde_json::from_slice::<SwapTransactionRecord>(&bytes) else {
            continue;
        };
        if validate_tx_record(paths, name_str, &record).is_err() {
            continue;
        }
        recover_single_tx(paths, &path, &record, expected_uid)?;
        recovered += 1;
    }
    Ok(recovered)
}

pub(crate) fn has_valid_startup_ack(
    paths: &InstallPaths,
    tx_id: &str,
    expected_token_sha256: &str,
    expected_uid: u32,
) -> bool {
    let ack_file = paths.expected_ack_file(tx_id);
    if verify_regular_file_owned(&ack_file, expected_uid).is_err() {
        return false;
    }
    let Ok(bytes) = fs::read(&ack_file) else {
        return false;
    };
    let Ok(ack) = serde_json::from_slice::<SwapAckRecord>(&bytes) else {
        return false;
    };
    ack.tx_id == tx_id && sha256_hex(ack.ack_token.as_bytes()) == expected_token_sha256
}

fn recover_single_tx(
    paths: &InstallPaths,
    tx_file: &Path,
    record: &SwapTransactionRecord,
    expected_uid: u32,
) -> Result<(), String> {
    let ack_file = paths.expected_ack_file(&record.tx_id);
    let backup_exists = fs::symlink_metadata(&record.backup_app).is_ok();
    let live_valid = verify_app_bundle_contents(&record.live_app, expected_uid).is_ok();

    match record.state {
        SwapState::Committed => {
            if backup_exists {
                drop(remove_verified_backup_dir(
                    paths,
                    &record.tx_id,
                    &record.backup_app,
                    expected_uid,
                ));
            }
        }
        SwapState::AwaitingStartupAck if live_valid => {
            if backup_exists {
                drop(remove_verified_backup_dir(
                    paths,
                    &record.tx_id,
                    &record.backup_app,
                    expected_uid,
                ));
            }
        }
        SwapState::Swapping | SwapState::RollingBack | SwapState::AwaitingStartupAck => {
            if !live_valid && backup_exists {
                verify_dir_owned(&record.backup_app, expected_uid)?;
                if fs::symlink_metadata(&record.live_app).is_ok() {
                    let failed = paths.expected_failed_dir(&record.tx_id);
                    drop(fs::rename(&record.live_app, &failed));
                }
                fs::rename(&record.backup_app, &record.live_app).map_err(|e| {
                    format!(
                        "restoring backup {} -> {}: {e}",
                        record.backup_app.display(),
                        record.live_app.display()
                    )
                })?;
            }
        }
    }
    drop(remove_verified_file(&ack_file, expected_uid));
    drop(remove_verified_file(tx_file, expected_uid));
    Ok(())
}

fn validate_tx_record(
    paths: &InstallPaths,
    tx_filename: &str,
    record: &SwapTransactionRecord,
) -> Result<(), String> {
    let Some(tx_id) = tx_filename
        .strip_prefix(TX_FILE_PREFIX)
        .and_then(|s| s.strip_suffix(TX_FILE_SUFFIX))
    else {
        return Err(format!("unexpected transaction filename: {tx_filename}"));
    };
    let (pid, _) =
        parse_tx_id(tx_id).ok_or_else(|| format!("malformed transaction id: {tx_id}"))?;
    if record.tx_id != tx_id || record.owner_pid != pid {
        return Err(format!(
            "transaction record id/pid mismatch in {tx_filename}"
        ));
    }
    if record.live_app != paths.canonical_live_app {
        return Err(format!(
            "transaction {tx_filename} belongs to a different installation"
        ));
    }
    if record.backup_app != paths.expected_backup_path(tx_id) {
        return Err(format!(
            "transaction {tx_filename} has unexpected backup path"
        ));
    }
    if record.staged_app != paths.expected_staged_app(tx_id) {
        return Err(format!(
            "transaction {tx_filename} has unexpected staged path"
        ));
    }
    let valid_hash = record.ack_token_sha256.len() == SHA256_HEX_LEN
        && record
            .ack_token_sha256
            .bytes()
            .all(|b| b.is_ascii_hexdigit());
    if !valid_hash {
        return Err(format!(
            "transaction {tx_filename} has invalid ack token digest"
        ));
    }
    Ok(())
}
