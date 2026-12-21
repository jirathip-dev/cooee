//! Low-level filesystem ownership, symlink-refusal, and atomic private JSON helpers.

use std::fs::{self, Metadata, OpenOptions};
use std::io::Write;
use std::path::Path;

use serde::Serialize;

use super::swap_paths::{InstallPaths, next_seq, parse_tx_id};

pub(crate) fn reject_if_symlink(path: &Path, label: &str) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            Err(format!("refusing symlink {label} at {}", path.display()))
        }
        Ok(_) | Err(_) => Ok(()),
    }
}

pub(crate) fn remove_verified_backup_dir(
    paths: &InstallPaths,
    tx_id: &str,
    backup_app: &Path,
    expected_uid: u32,
) -> Result<(), String> {
    if parse_tx_id(tx_id).is_none() {
        return Err(format!(
            "refusing to remove backup for invalid tx_id: {tx_id}"
        ));
    }
    let expected = paths.expected_backup_path(tx_id);
    if backup_app != expected || backup_app.parent() != Some(paths.canonical_parent.as_path()) {
        return Err(format!(
            "refusing to remove unexpected backup path {}",
            backup_app.display()
        ));
    }
    verify_dir_owned(backup_app, expected_uid)?;
    fs::remove_dir_all(backup_app)
        .map_err(|e| format!("removing backup {}: {e}", backup_app.display()))
}

pub(crate) fn remove_owned_dir_unchecked_name(dir: &Path, expected_uid: u32) -> Result<(), String> {
    verify_dir_owned(dir, expected_uid)?;
    fs::remove_dir_all(dir).map_err(|e| format!("removing {}: {e}", dir.display()))
}

pub(crate) fn remove_verified_file(path: &Path, expected_uid: u32) -> Result<(), String> {
    if fs::symlink_metadata(path).is_err() {
        return Ok(());
    }
    verify_regular_file_owned(path, expected_uid)?;
    fs::remove_file(path).map_err(|e| format!("removing {}: {e}", path.display()))
}

pub(crate) fn verify_regular_file_owned(
    path: &Path,
    expected_uid: u32,
) -> Result<Metadata, String> {
    let meta =
        fs::symlink_metadata(path).map_err(|e| format!("inspecting {}: {e}", path.display()))?;
    validate_regular_file_meta(path, &meta, expected_uid)?;
    Ok(meta)
}

pub(crate) fn validate_regular_file_meta(
    path: &Path,
    meta: &Metadata,
    expected_uid: u32,
) -> Result<(), String> {
    let ft = meta.file_type();
    if ft.is_symlink() || !ft.is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    verify_owner_uid(path, meta, expected_uid)
}

pub(crate) fn verify_dir_owned(path: &Path, expected_uid: u32) -> Result<Metadata, String> {
    let meta =
        fs::symlink_metadata(path).map_err(|e| format!("inspecting {}: {e}", path.display()))?;
    validate_dir_meta(path, &meta, expected_uid)?;
    Ok(meta)
}

fn validate_dir_meta(path: &Path, meta: &Metadata, expected_uid: u32) -> Result<(), String> {
    let ft = meta.file_type();
    if ft.is_symlink() || !ft.is_dir() {
        return Err(format!("{} is not a real directory", path.display()));
    }
    verify_owner_uid(path, meta, expected_uid)
}

pub(crate) fn verify_app_bundle_contents(app_dir: &Path, expected_uid: u32) -> Result<(), String> {
    let contents = app_dir.join("Contents");
    verify_dir_owned(&contents, expected_uid)?;
    let plist = contents.join("Info.plist");
    verify_regular_file_owned(&plist, expected_uid)?;
    Ok(())
}

pub(crate) fn write_json_atomic_private(
    path: &Path,
    value: &impl Serialize,
    expected_uid: u32,
) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        validate_regular_file_meta(path, &meta, expected_uid)?;
    }
    let parent = path
        .parent()
        .ok_or_else(|| format!("missing parent directory for {}", path.display()))?;
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| format!("serializing update metadata: {e}"))?;

    let tmp_path = parent.join(format!(
        ".cooee-update-tmp-{}-{}.json",
        std::process::id(),
        next_seq()
    ));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(&tmp_path)
        .map_err(|e| format!("creating {}: {e}", tmp_path.display()))?;
    if let Err(err) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
        drop(file);
        drop(fs::remove_file(&tmp_path));
        return Err(format!("writing {}: {err}", tmp_path.display()));
    }
    drop(file);
    fs::rename(&tmp_path, path).map_err(|e| {
        drop(fs::remove_file(&tmp_path));
        format!("committing {}: {e}", path.display())
    })
}

#[cfg(unix)]
pub(crate) fn current_effective_uid(probe_dir: &Path) -> Result<u32, String> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

    let probe_path = probe_dir.join(format!(
        ".cooee-uid-probe-{}-{}",
        std::process::id(),
        next_seq()
    ));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&probe_path)
        .map_err(|e| format!("probing ownership in {}: {e}", probe_dir.display()))?;
    let uid = file
        .metadata()
        .map(|m| m.uid())
        .map_err(|e| format!("reading ownership metadata in {}: {e}", probe_dir.display()));
    drop(file);
    drop(fs::remove_file(&probe_path));
    uid
}

#[cfg(not(unix))]
pub(crate) fn current_effective_uid(_probe_dir: &Path) -> Result<u32, String> {
    Ok(0)
}

#[cfg(unix)]
fn verify_owner_uid(path: &Path, meta: &Metadata, expected_uid: u32) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let actual = meta.uid();
    if actual != expected_uid {
        return Err(format!(
            "{} is owned by uid {actual}, expected {expected_uid}",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(not(unix))]
fn verify_owner_uid(_path: &Path, _meta: &Metadata, _expected_uid: u32) -> Result<(), String> {
    Ok(())
}

#[cfg(unix)]
pub(crate) fn verify_same_file_identity(
    path: &Path,
    opened: &Metadata,
    on_disk: &Metadata,
) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    if opened.dev() != on_disk.dev() || opened.ino() != on_disk.ino() {
        return Err(format!(
            "{} changed concurrently while opening",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(not(unix))]
pub(crate) fn verify_same_file_identity(
    _path: &Path,
    _opened: &Metadata,
    _on_disk: &Metadata,
) -> Result<(), String> {
    Ok(())
}
