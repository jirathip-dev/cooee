//! A persona's own config folder for its harness (#909): only the owner's sign-in, linked or copied.

use std::path::{Path, PathBuf};

use crate::shed_proto;

/// A persona's own config folder `run/home` (#909) and the variable pointing the agent at it, by shed's `record`: its `login_share` linked or copied from the owner's `default_folder` under `owner`; none where the record names no such folder or the sign-in isn't all files there; errors making it.
#[expect(clippy::missing_errors_doc, reason = "one doc line names the error")]
pub fn own_home(
    record: &shed_proto::Provider,
    owner: &Path,
    run: &Path,
) -> std::io::Result<Option<(String, PathBuf)>> {
    let (Some(var), Some(from), Some(share)) = (
        &record.config_dir_var,
        &record.default_folder,
        &record.login_share,
    ) else {
        return Ok(None);
    };
    let from = owner.join(from.strip_prefix("~/").unwrap_or(from));
    let mut all = share.link.iter().chain(&share.copy).peekable();
    let keychain = share.keychain_token && cfg!(target_os = "macos");
    if keychain || all.peek().is_none() || !all.all(|p| from.join(p).is_file()) {
        return Ok(None);
    }
    let home = run.join("home");
    let made = |p: &String| -> std::io::Result<PathBuf> {
        let to = home.join(p);
        std::fs::create_dir_all(to.parent().unwrap_or(&home))?;
        if to.symlink_metadata().is_ok() {
            std::fs::remove_file(&to)?;
        }
        Ok(to)
    };
    for p in &share.link {
        std::os::unix::fs::symlink(from.join(p), made(p)?)?;
    }
    for p in &share.copy {
        std::fs::copy(from.join(p), made(p)?)?;
    }
    Ok(Some((var.clone(), home)))
}
