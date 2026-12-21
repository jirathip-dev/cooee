//! Crash-recoverable atomic `.app` bundle swap transaction (`PendingAppSwap`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::swap_fs::{
    reject_if_symlink, remove_owned_dir_unchecked_name, remove_verified_backup_dir,
    remove_verified_file, verify_dir_owned, write_json_atomic_private,
};
use super::swap_paths::{InstallPaths, parse_tx_id};
pub(crate) use super::swap_paths::{SwapState, SwapTransactionRecord, generate_ack_token};
use super::swap_recovery::has_valid_startup_ack;
use super::verify::sha256_hex;

/// Environment variable passing the active update transaction ID to the relaunched app.
pub(crate) const UPDATE_TX_ID_ENV: &str = "COOEE_UPDATE_TX_ID";

/// Environment variable passing the single-use startup ack token to the relaunched app.
pub(crate) const UPDATE_ACK_TOKEN_ENV: &str = "COOEE_UPDATE_ACK_TOKEN";

/// Default maximum time the old process waits for the relaunched app to acknowledge startup.
pub(crate) const DEFAULT_STARTUP_ACK_TIMEOUT: Duration = Duration::from_secs(15);

/// Default polling interval while waiting for startup acknowledgement.
pub(crate) const DEFAULT_STARTUP_ACK_POLL: Duration = Duration::from_millis(100);

/// Active recoverable app-bundle swap transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingAppSwap {
    paths: InstallPaths,
    record: SwapTransactionRecord,
    failed_app: PathBuf,
    expected_uid: u32,
    had_live: bool,
}

impl PendingAppSwap {
    /// Begins an atomic swap using `std::fs::rename`.
    pub(crate) fn begin(
        paths: &InstallPaths,
        tx_id: &str,
        ack_token: &str,
        expected_uid: u32,
        tag: &str,
    ) -> Result<Self, String> {
        let failed = paths.expected_failed_dir(tx_id);
        Self::begin_with(
            paths,
            tx_id,
            std::process::id(),
            ack_token,
            expected_uid,
            &failed,
            tag,
            |from, to| fs::rename(from, to),
        )
    }

    /// Moves `live_app` to `backup_app`, installs `staged_app` at `live_app`, and records
    /// [`SwapState::AwaitingStartupAck`] so rollback protection remains active until startup ack.
    #[allow(
        clippy::too_many_arguments,
        reason = "internal transaction constructor with injectable rename hook for tests"
    )]
    pub(crate) fn begin_with<F>(
        paths: &InstallPaths,
        tx_id: &str,
        owner_pid: u32,
        ack_token: &str,
        expected_uid: u32,
        failed_app: &Path,
        tag: &str,
        rename_fn: F,
    ) -> Result<Self, String>
    where
        F: Fn(&Path, &Path) -> io::Result<()>,
    {
        let mut record =
            prepare_swap_record(paths, tx_id, owner_pid, ack_token, expected_uid, tag)?;
        let tx_file = paths.expected_tx_file(tx_id);
        let had_live = move_live_to_backup(&record, &tx_file, expected_uid, &rename_fn)?;

        if let Err(swap_err) = rename_fn(&record.staged_app, &record.live_app) {
            record.state = SwapState::RollingBack;
            drop(write_json_atomic_private(&tx_file, &record, expected_uid));
            return Err(rollback_failed_swap(
                &record.live_app,
                &record.backup_app,
                &tx_file,
                had_live,
                expected_uid,
                &swap_err,
                &rename_fn,
            ));
        }

        record.state = SwapState::AwaitingStartupAck;
        write_json_atomic_private(&tx_file, &record, expected_uid)?;
        Ok(Self {
            paths: paths.clone(),
            record,
            failed_app: failed_app.to_path_buf(),
            expected_uid,
            had_live,
        })
    }

    /// Waits for the newly launched replacement process to write a verified startup ack file.
    pub(crate) async fn wait_for_startup_ack(
        &self,
        timeout: Duration,
        poll_interval: Duration,
    ) -> Result<(), String> {
        let deadline = tokio::time::Instant::now() + timeout;
        let step = poll_interval.max(Duration::from_millis(5));
        loop {
            if has_valid_startup_ack(
                &self.paths,
                &self.record.tx_id,
                &self.record.ack_token_sha256,
                self.expected_uid,
            ) {
                return Ok(());
            }
            let now = tokio::time::Instant::now();
            if now >= deadline {
                return Err(format!(
                    "updated {} did not acknowledge startup within {}ms",
                    self.paths.live_name,
                    timeout.as_millis()
                ));
            }
            tokio::time::sleep(step.min(deadline.saturating_duration_since(now))).await;
        }
    }

    /// Rolls back a swapped bundle using `std::fs::rename`.
    #[must_use]
    pub(crate) fn rollback(&self, cause: &str) -> String {
        self.rollback_with(cause, |from, to| fs::rename(from, to))
    }

    /// Rolls back a swapped bundle by restoring `backup_app -> live_app`.
    #[must_use]
    pub(crate) fn rollback_with<F>(&self, cause: &str, rename_fn: F) -> String
    where
        F: Fn(&Path, &Path) -> io::Result<()>,
    {
        let tx_file = self.paths.expected_tx_file(&self.record.tx_id);
        let ack_file = self.paths.expected_ack_file(&self.record.tx_id);
        let mut rolling = self.record.clone();
        rolling.state = SwapState::RollingBack;
        drop(write_json_atomic_private(
            &tx_file,
            &rolling,
            self.expected_uid,
        ));

        if !self.had_live {
            drop(remove_verified_file(&ack_file, self.expected_uid));
            drop(remove_verified_file(&tx_file, self.expected_uid));
            return cause.to_owned();
        }
        if let Err(err) = self.prepare_rollback_target(&rename_fn) {
            return format!("{cause}; {err}");
        }
        match rename_fn(&self.record.backup_app, &self.record.live_app) {
            Ok(()) => {
                drop(remove_verified_file(&ack_file, self.expected_uid));
                drop(remove_verified_file(&tx_file, self.expected_uid));
                if fs::symlink_metadata(&self.failed_app).is_ok() {
                    drop(remove_owned_dir_unchecked_name(
                        &self.failed_app,
                        self.expected_uid,
                    ));
                }
                format!("{cause}; restored previous installation")
            }
            Err(rb_err) => format!(
                "{cause}; restoration from {} failed: {rb_err}; previous app preserved at {}",
                self.record.backup_app.display(),
                self.record.backup_app.display()
            ),
        }
    }

    fn prepare_rollback_target<F>(&self, rename_fn: &F) -> Result<(), String>
    where
        F: Fn(&Path, &Path) -> io::Result<()>,
    {
        verify_dir_owned(&self.record.backup_app, self.expected_uid).map_err(|err| {
            format!(
                "restoration failed: backup {} is invalid or missing ({err})",
                self.record.backup_app.display()
            )
        })?;
        if fs::symlink_metadata(&self.failed_app).is_ok() {
            remove_owned_dir_unchecked_name(&self.failed_app, self.expected_uid).map_err(
                |err| {
                    format!(
                        "restoration failed while clearing {}: {err}; previous app preserved at {}",
                        self.failed_app.display(),
                        self.record.backup_app.display()
                    )
                },
            )?;
        }
        if fs::symlink_metadata(&self.record.live_app).is_ok() {
            rename_fn(&self.record.live_app, &self.failed_app).map_err(|err| {
                format!(
                    "restoration failed while moving broken app aside: {err}; previous app preserved at {}",
                    self.record.backup_app.display()
                )
            })?;
        }
        Ok(())
    }

    /// Transitions the transaction to [`SwapState::Committed`] and removes verified backup and journal files.
    pub(crate) fn commit(&self) {
        let tx_file = self.paths.expected_tx_file(&self.record.tx_id);
        let ack_file = self.paths.expected_ack_file(&self.record.tx_id);
        let mut committed = self.record.clone();
        committed.state = SwapState::Committed;
        drop(write_json_atomic_private(
            &tx_file,
            &committed,
            self.expected_uid,
        ));

        if self.had_live && fs::symlink_metadata(&self.record.backup_app).is_ok() {
            drop(remove_verified_backup_dir(
                &self.paths,
                &self.record.tx_id,
                &self.record.backup_app,
                self.expected_uid,
            ));
        }
        drop(remove_verified_file(&ack_file, self.expected_uid));
        drop(remove_verified_file(&tx_file, self.expected_uid));
    }
}

fn prepare_swap_record(
    paths: &InstallPaths,
    tx_id: &str,
    owner_pid: u32,
    ack_token: &str,
    expected_uid: u32,
    tag: &str,
) -> Result<SwapTransactionRecord, String> {
    let (parsed_pid, _) =
        parse_tx_id(tx_id).ok_or_else(|| format!("invalid transaction id: {tx_id}"))?;
    if parsed_pid != owner_pid {
        return Err(format!(
            "transaction id {tx_id} does not match owner pid {owner_pid}"
        ));
    }
    let backup_app = paths.expected_backup_path(tx_id);
    let staged_app = paths.expected_staged_app(tx_id);
    let tx_file = paths.expected_tx_file(tx_id);

    verify_dir_owned(&staged_app, expected_uid)?;
    reject_if_symlink(&backup_app, "backup bundle")?;
    if fs::symlink_metadata(&backup_app).is_ok() {
        return Err(format!(
            "backup path already exists: {}",
            backup_app.display()
        ));
    }

    let record = SwapTransactionRecord {
        tx_id: tx_id.to_owned(),
        owner_pid,
        live_app: paths.canonical_live_app.clone(),
        backup_app,
        staged_app,
        tag: tag.to_owned(),
        state: SwapState::Swapping,
        ack_token_sha256: sha256_hex(ack_token.as_bytes()),
    };
    write_json_atomic_private(&tx_file, &record, expected_uid)?;
    Ok(record)
}

fn move_live_to_backup<F>(
    record: &SwapTransactionRecord,
    tx_file: &Path,
    expected_uid: u32,
    rename_fn: &F,
) -> Result<bool, String>
where
    F: Fn(&Path, &Path) -> io::Result<()>,
{
    let had_live = fs::symlink_metadata(&record.live_app).is_ok();
    if had_live {
        verify_dir_owned(&record.live_app, expected_uid)?;
        if let Err(err) = rename_fn(&record.live_app, &record.backup_app) {
            drop(remove_verified_file(tx_file, expected_uid));
            return Err(format!(
                "moving current app {} to backup: {err}",
                record.live_app.display()
            ));
        }
    }
    Ok(had_live)
}

fn rollback_failed_swap<F>(
    live_app: &Path,
    backup_app: &Path,
    tx_file: &Path,
    had_live: bool,
    expected_uid: u32,
    swap_err: &io::Error,
    rename_fn: &F,
) -> String
where
    F: Fn(&Path, &Path) -> io::Result<()>,
{
    if !had_live {
        drop(remove_verified_file(tx_file, expected_uid));
        return format!(
            "installing new bundle at {}: {swap_err}",
            live_app.display()
        );
    }
    match rename_fn(backup_app, live_app) {
        Ok(()) => {
            drop(remove_verified_file(tx_file, expected_uid));
            format!(
                "installing new bundle at {}: {swap_err}; restored previous installation",
                live_app.display()
            )
        }
        Err(rb_err) => format!(
            "installing new bundle at {}: {swap_err}; rollback from {} failed: {rb_err}",
            live_app.display(),
            backup_app.display()
        ),
    }
}
