//! Fetching a release's build beside the binary and checking it: its sha256, its signature and its `--version`.

use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use base64::{Engine, engine::general_purpose::STANDARD as B64};
use cooee_core::Config;
use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier};

use super::{Asset, KEY, asset, download, locate, source, tagged};
use crate::setup;

/// Whether `says`, a build's `--version` line, names the feed's `version`; a leading `v` on either is no difference.
pub(super) fn names(says: &str, version: &str) -> bool {
    let named = says.split_whitespace().nth(1).and_then(tagged);
    named.is_some_and(|n| Some(n) == tagged(version))
}

fn verify(asset: &Asset, data: &[u8], key: Option<&str>, name: &str) -> Result<(), String> {
    if cooee_core::sha256(data) != asset.sha256 {
        return Err(format!("{name} doesn't match its sha256"));
    }
    let sig = asset
        .signature
        .as_deref()
        .ok_or(format!("{name} is unsigned"))?;
    let key = key.ok_or("no update key is set, so no build can be verified")?;
    let key = B64
        .decode(key)
        .ok()
        .and_then(|k| VerifyingKey::from_sec1_bytes(&k).ok())
        .ok_or("update_key is no base64 P-256 public key")?;
    let bad = format!("{name}'s signature doesn't verify");
    let sig = B64
        .decode(sig)
        .ok()
        .and_then(|s| Signature::from_der(&s).ok())
        .ok_or(bad.clone())?;
    key.verify(data, &sig).map_err(|_| bad)
}

/// Why an install failed: the release's fault, so it waits for a newer one, or this Mac's (its files), so the next
/// run tries the same release again.
pub(super) enum Fault {
    Release(String),
    Local(String),
}

pub(super) fn fetch(
    config: &Config,
    new: &Path,
    version: &str,
    found: &Asset,
) -> Result<(), Fault> {
    let (name, local) = (asset(), |e: std::io::Error| Fault::Local(e.to_string()));
    if !download(&locate(source(config), &found.url), new) {
        return Err(Fault::Release(format!("downloading {name} failed")));
    }
    let data = fs::read(new).map_err(local)?;
    let key = config.update_key.as_deref().or(KEY);
    verify(found, &data, key, &name).map_err(Fault::Release)?;
    fs::set_permissions(new, fs::Permissions::from_mode(0o755)).map_err(local)?;
    let says = setup::output(&[&new.display().to_string(), "--version"]).unwrap_or_default();
    if !names(&says, version) {
        let says = says.trim();
        return Err(Fault::Release(format!(
            "its --version names another build: {says}"
        )));
    }
    Ok(())
}
