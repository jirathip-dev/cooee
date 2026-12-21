//! Security, codesign, atomic swap, rollback, startup-ack, and crash-recovery tests.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::codesign::{
    CodeSignInfo, developer_id_requirement, parse_codesign_info, verify_staged_code_signature_with,
};
use super::swap::{PendingAppSwap, SwapState, SwapTransactionRecord, generate_ack_token};
use super::swap_fs::current_effective_uid;
use super::swap_paths::{InstallPaths, UpdateLock, next_tx_id, parse_tx_id};
use super::swap_recovery::{acknowledge_pending_update, recover_interrupted_swaps};
use super::verify::sha256_hex;

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("{prefix}-{}", next_tx_id()));
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn make_bundle(dir: &Path, marker: &str) -> io::Result<()> {
    let contents = dir.join("Contents");
    let macos = contents.join("MacOS");
    fs::create_dir_all(&macos)?;
    fs::write(
        contents.join("Info.plist"),
        format!("<plist>{marker}</plist>"),
    )?;
    fs::write(macos.join("cooee-desktop"), marker)?;
    Ok(())
}

fn signed_info(id: &str, team: &str) -> CodeSignInfo {
    CodeSignInfo {
        identifier: Some(id.to_owned()),
        team_id: Some(team.to_owned()),
        authorities: vec![
            "Developer ID Application: Example Corp (TEAM123456)".to_owned(),
            "Developer ID Certification Authority".to_owned(),
        ],
        adhoc: false,
    }
}

#[test]
fn codesign_parsing_and_fail_closed_verification() {
    let raw = "\
Executable=/Applications/Cooee.app/Contents/MacOS/cooee-desktop
Identifier=com.jirathip.cooee.desktop
Authority=Developer ID Application: Example (TEAM123456)
TeamIdentifier=TEAM123456
";
    let parsed = parse_codesign_info(raw);
    assert_eq!(
        parsed.identifier.as_deref(),
        Some("com.jirathip.cooee.desktop")
    );
    assert_eq!(parsed.team_id.as_deref(), Some("TEAM123456"));
    assert!(!parsed.adhoc);

    assert!(developer_id_requirement("com.jirathip.cooee.desktop", "TEAM123456").is_ok());
    assert!(developer_id_requirement("bad id", "TEAM123456").is_err());
    assert!(developer_id_requirement("com.jirathip.cooee.desktop", "SHORT").is_err());

    let live = Path::new("/Applications/Cooee.app");
    let staged = Path::new("/Applications/.stage/Cooee.app");
    let ok = verify_staged_code_signature_with(
        live,
        staged,
        "com.jirathip.cooee.desktop",
        Some("TEAM123456"),
        |_| Ok(signed_info("com.jirathip.cooee.desktop", "TEAM123456")),
        |_, _| Ok(()),
    );
    assert!(ok.is_ok());

    let mismatched_team = verify_staged_code_signature_with(
        live,
        staged,
        "com.jirathip.cooee.desktop",
        None,
        |p| {
            if p == live {
                Ok(signed_info("com.jirathip.cooee.desktop", "TEAM123456"))
            } else {
                Ok(signed_info("com.jirathip.cooee.desktop", "EVIL999999"))
            }
        },
        |_, _| Ok(()),
    );
    assert!(mismatched_team.is_err());

    let adhoc = verify_staged_code_signature_with(
        live,
        staged,
        "com.jirathip.cooee.desktop",
        None,
        |_| {
            Ok(CodeSignInfo {
                identifier: Some("com.jirathip.cooee.desktop".to_owned()),
                team_id: None,
                authorities: Vec::new(),
                adhoc: true,
            })
        },
        |_, _| Ok(()),
    );
    assert!(adhoc.is_err());
}

#[tokio::test]
async fn atomic_swap_ack_and_commit_replaces_bundle_and_cleans_backup() -> Result<(), String> {
    let tmp = TempDir::new("cooee-swap-commit").map_err(|e| e.to_string())?;
    let live = tmp.path().join("Cooee.app");
    make_bundle(&live, "v1").map_err(|e| e.to_string())?;

    let paths = InstallPaths::from_live_app(&live)?;
    let uid = current_effective_uid(&paths.canonical_parent)?;
    let tx_id = next_tx_id();
    assert!(parse_tx_id(&tx_id).is_some());

    let staged = paths.expected_staged_app(&tx_id);
    make_bundle(&staged, "v2").map_err(|e| e.to_string())?;
    let token = generate_ack_token(&tx_id);

    let swap = PendingAppSwap::begin(&paths, &tx_id, &token, uid, "v0.2.0")?;
    assert!(paths.expected_backup_path(&tx_id).is_dir());

    let acked = acknowledge_pending_update(&live, &tx_id, &token)?;
    assert!(acked);
    swap.wait_for_startup_ack(Duration::from_millis(500), Duration::from_millis(10))
        .await?;
    swap.commit();

    let installed =
        fs::read_to_string(live.join("Contents/MacOS/cooee-desktop")).map_err(|e| e.to_string())?;
    assert_eq!(installed, "v2");
    assert!(!paths.expected_backup_path(&tx_id).exists());
    assert!(!paths.expected_tx_file(&tx_id).exists());
    Ok(())
}

#[test]
fn atomic_swap_rollback_restores_previous_bundle() -> Result<(), String> {
    let tmp = TempDir::new("cooee-swap-rollback").map_err(|e| e.to_string())?;
    let live = tmp.path().join("Cooee.app");
    make_bundle(&live, "v1").map_err(|e| e.to_string())?;

    let paths = InstallPaths::from_live_app(&live)?;
    let uid = current_effective_uid(&paths.canonical_parent)?;
    let tx_id = next_tx_id();
    make_bundle(&paths.expected_staged_app(&tx_id), "v2-broken").map_err(|e| e.to_string())?;
    let token = generate_ack_token(&tx_id);

    let swap = PendingAppSwap::begin(&paths, &tx_id, &token, uid, "v0.2.0")?;
    let msg = swap.rollback("relaunch failed");
    assert!(msg.contains("restored previous installation"));

    let restored =
        fs::read_to_string(live.join("Contents/MacOS/cooee-desktop")).map_err(|e| e.to_string())?;
    assert_eq!(restored, "v1");
    assert!(!paths.expected_backup_path(&tx_id).exists());
    assert!(!paths.expected_tx_file(&tx_id).exists());
    Ok(())
}

#[test]
fn recover_interrupted_swap_restores_backup_when_live_missing() -> Result<(), String> {
    let tmp = TempDir::new("cooee-swap-recover").map_err(|e| e.to_string())?;
    let live = tmp.path().join("Cooee.app");
    let paths = InstallPaths::from_live_app(&live)?;
    let tx_id = next_tx_id();
    let backup = paths.expected_backup_path(&tx_id);
    make_bundle(&backup, "v1-backup").map_err(|e| e.to_string())?;

    let record = SwapTransactionRecord {
        tx_id: tx_id.clone(),
        owner_pid: std::process::id(),
        live_app: paths.canonical_live_app.clone(),
        backup_app: backup,
        staged_app: paths.expected_staged_app(&tx_id),
        tag: "v0.2.0".to_owned(),
        state: SwapState::Swapping,
        ack_token_sha256: sha256_hex(b"token"),
    };
    let tx_bytes = serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?;
    fs::write(paths.expected_tx_file(&tx_id), tx_bytes).map_err(|e| e.to_string())?;

    let count = recover_interrupted_swaps(&live)?;
    assert_eq!(count, 1);
    let restored =
        fs::read_to_string(live.join("Contents/MacOS/cooee-desktop")).map_err(|e| e.to_string())?;
    assert_eq!(restored, "v1-backup");
    Ok(())
}

#[test]
fn update_lock_blocks_second_concurrent_holder() -> Result<(), String> {
    let tmp = TempDir::new("cooee-swap-lock").map_err(|e| e.to_string())?;
    let live = tmp.path().join("Cooee.app");
    make_bundle(&live, "v1").map_err(|e| e.to_string())?;
    let paths = InstallPaths::from_live_app(&live)?;

    let first = UpdateLock::try_acquire(&paths)?;
    assert!(first.is_some());
    let second = UpdateLock::try_acquire(&paths)?;
    assert!(second.is_none());
    drop(first);
    let third = UpdateLock::try_acquire(&paths)?;
    assert!(third.is_some());
    Ok(())
}

#[cfg(unix)]
#[test]
fn install_paths_refuses_symlink_app_bundle() -> Result<(), String> {
    use std::os::unix::fs::symlink;

    let tmp = TempDir::new("cooee-swap-symlink").map_err(|e| e.to_string())?;
    let real_app = tmp.path().join("Real.app");
    make_bundle(&real_app, "real").map_err(|e| e.to_string())?;
    let link_app = tmp.path().join("Cooee.app");
    symlink(&real_app, &link_app).map_err(|e| e.to_string())?;

    let err = InstallPaths::from_live_app(&link_app);
    assert!(err.is_err());
    Ok(())
}
