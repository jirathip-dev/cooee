//! End-to-end update installer: download tarball + `SHA256SUMS`, verify SHA-256 and tar paths,
//! verify Developer ID signature on macOS, atomically swap `Cooee.app`, and relaunch.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::codesign::verify_staged_code_signature;
use super::github::{build_download_client, download_bytes, download_to_file};
use super::swap::{
    DEFAULT_STARTUP_ACK_POLL, DEFAULT_STARTUP_ACK_TIMEOUT, PendingAppSwap, UPDATE_ACK_TOKEN_ENV,
    UPDATE_TX_ID_ENV, generate_ack_token,
};
use super::swap_paths::{InstallPaths, UpdateLock, next_tx_id};
use super::swap_recovery::recover_interrupted_swaps_locked;
use super::verify::{list_tar_entries, validate_tar_entries, verify_sha256sums_file};
use super::{
    APP_BUNDLE_NAME, APP_EXECUTABLE_NAME, AvailableUpdate, InstallStage, SHA256SUMS_ASSET,
};

/// Result of a completed in-app update installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstallOutcome {
    pub tag: String,
    pub live_app: PathBuf,
}

struct StageDirGuard(PathBuf);

impl Drop for StageDirGuard {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

/// Downloads, verifies, extracts, atomically swaps, and relaunches `update` for `live_app`.
pub(crate) async fn install_update<F>(
    update: &AvailableUpdate,
    live_app: &Path,
    mut on_stage: F,
) -> Result<InstallOutcome, String>
where
    F: FnMut(InstallStage),
{
    let paths = InstallPaths::from_live_app(live_app)?;
    let lock = UpdateLock::try_acquire(&paths)?
        .ok_or_else(|| "another update is already in progress".to_owned())?;
    drop(recover_interrupted_swaps_locked(&paths, lock.uid()));

    let tx_id = next_tx_id();
    let stage_dir = paths.expected_stage_dir(&tx_id);
    fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("creating staging dir {}: {e}", stage_dir.display()))?;
    let _stage_guard = StageDirGuard(stage_dir.clone());

    let tarball_path = stage_dir.join(&update.asset_name);
    on_stage(InstallStage::Downloading);
    let client = build_download_client()?;
    let sums_bytes = download_bytes(&client, &update.sums_url, SHA256SUMS_ASSET).await?;
    let sums_text = String::from_utf8(sums_bytes)
        .map_err(|e| format!("{SHA256SUMS_ASSET} is not valid UTF-8: {e}"))?;
    download_to_file(
        &client,
        &update.asset_url,
        &update.asset_name,
        &tarball_path,
    )
    .await?;

    on_stage(InstallStage::Verifying);
    verify_sha256sums_file(&sums_text, &update.asset_name, &tarball_path)?;
    let listing = list_tar_entries(&tarball_path)
        .map_err(|e| format!("listing {}: {e}", tarball_path.display()))?;
    validate_tar_entries(&listing)?;

    on_stage(InstallStage::Extracting);
    extract_tarball(&tarball_path, &stage_dir)?;
    let staged_app = paths.expected_staged_app(&tx_id);
    verify_extracted_bundle(&staged_app)?;
    if cfg!(target_os = "macos") {
        verify_staged_code_signature(&paths.canonical_live_app, &staged_app)?;
    }

    on_stage(InstallStage::Swapping);
    let ack_token = generate_ack_token(&tx_id);
    let swap = PendingAppSwap::begin(&paths, &tx_id, &ack_token, lock.uid(), &update.tag)?;

    on_stage(InstallStage::Relaunching);
    if let Err(err) = relaunch_app_bundle(&paths.canonical_live_app, &tx_id, &ack_token) {
        return Err(swap.rollback(&err));
    }
    if let Err(err) = swap
        .wait_for_startup_ack(DEFAULT_STARTUP_ACK_TIMEOUT, DEFAULT_STARTUP_ACK_POLL)
        .await
    {
        return Err(swap.rollback(&err));
    }
    swap.commit();

    Ok(InstallOutcome {
        tag: update.tag.clone(),
        live_app: paths.canonical_live_app,
    })
}

fn extract_tarball(tarball: &Path, stage_dir: &Path) -> Result<(), String> {
    let out = Command::new("/usr/bin/tar")
        .arg("-xzf")
        .arg(tarball)
        .arg("-C")
        .arg(stage_dir)
        .output()
        .map_err(|e| format!("running tar -xzf: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "extracting update archive failed: {}",
            stderr.trim()
        ));
    }
    Ok(())
}

fn verify_extracted_bundle(staged_app: &Path) -> Result<(), String> {
    let plist = staged_app.join("Contents/Info.plist");
    let exe = staged_app.join("Contents/MacOS").join(APP_EXECUTABLE_NAME);
    if !plist.is_file() {
        return Err(format!(
            "extracted {APP_BUNDLE_NAME} is missing Contents/Info.plist"
        ));
    }
    if !exe.is_file() {
        return Err(format!(
            "extracted {APP_BUNDLE_NAME} is missing Contents/MacOS/{APP_EXECUTABLE_NAME}"
        ));
    }
    Ok(())
}

/// Launches the swapped macOS `.app` bundle via `/usr/bin/open -n -a`, passing the
/// startup acknowledgement transaction ID and token through `--env`.
pub(crate) fn relaunch_app_bundle(
    live_app: &Path,
    tx_id: &str,
    ack_token: &str,
) -> Result<(), String> {
    let tx_env = format!("{UPDATE_TX_ID_ENV}={tx_id}");
    let ack_env = format!("{UPDATE_ACK_TOKEN_ENV}={ack_token}");
    let out = Command::new("/usr/bin/open")
        .args(["-n", "--env", &tx_env, "--env", &ack_env, "-a"])
        .arg(live_app)
        .output()
        .map_err(|e| format!("launching {}: {e}", live_app.display()))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "relaunching {} failed: {}",
            live_app.display(),
            stderr.trim()
        ));
    }
    Ok(())
}
