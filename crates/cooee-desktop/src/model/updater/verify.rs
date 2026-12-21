//! SHA-256 checksum and tar archive path-traversal verification for the pure-Rust updater.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path};
use std::process::Command;

use sha2::{Digest, Sha256};

use super::{APP_BUNDLE_NAME, SHA256SUMS_ASSET};

const HASH_BUF_LEN: usize = 64 * 1024;

/// Computes lowercase hex SHA-256 of an in-memory byte slice.
#[must_use]
pub(crate) fn sha256_hex(data: &[u8]) -> String {
    encode_hex(&Sha256::digest(data))
}

/// Streams a file from disk and returns its lowercase hex SHA-256 digest.
pub(crate) fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        fs::File::open(path).map_err(|e| format!("opening {} for SHA-256: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; HASH_BUF_LEN];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("reading {} for SHA-256: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        if let Some(chunk) = buf.get(..n) {
            hasher.update(chunk);
        }
    }
    Ok(encode_hex(&hasher.finalize()))
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(out, "{b:02x}").ok();
    }
    out
}

/// Parses `SHA256SUMS` lines (`<64-hex>  <name>` or `<64-hex> *<name>`) into `(hex_lower, name)`.
#[must_use]
pub(crate) fn parse_sha256sums(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let (hex, rest) = line.trim().split_once(char::is_whitespace)?;
            let name = rest.trim_start().trim_start_matches('*');
            let name = name.strip_prefix("./").unwrap_or(name);
            let valid_hex = hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit());
            (valid_hex && !name.is_empty()).then(|| (hex.to_ascii_lowercase(), name.to_owned()))
        })
        .collect()
}

fn expected_sha256(sums_text: &str, asset_name: &str) -> Result<String, String> {
    let normalized = asset_name.strip_prefix("./").unwrap_or(asset_name);
    parse_sha256sums(sums_text)
        .into_iter()
        .find_map(|(hex, name)| (name == normalized).then_some(hex))
        .ok_or_else(|| format!("{SHA256SUMS_ASSET} has no entry for {normalized}"))
}

/// Verifies a downloaded file at `path` against `asset_name`'s digest in `SHA256SUMS`.
pub(crate) fn verify_sha256sums_file(
    sums_text: &str,
    asset_name: &str,
    path: &Path,
) -> Result<(), String> {
    let expected = expected_sha256(sums_text, asset_name)?;
    let actual = sha256_file(path)?;
    if actual != expected {
        return Err(format!(
            "{asset_name}: SHA-256 mismatch (expected {expected}, got {actual})"
        ));
    }
    Ok(())
}

/// Verifies in-memory `data` against `asset_name`'s digest in `SHA256SUMS`.
#[cfg(test)]
pub(crate) fn verify_sha256sums_bytes(
    sums_text: &str,
    asset_name: &str,
    data: &[u8],
) -> Result<(), String> {
    let expected = expected_sha256(sums_text, asset_name)?;
    let actual = sha256_hex(data);
    if actual != expected {
        return Err(format!(
            "{asset_name}: SHA-256 mismatch (expected {expected}, got {actual})"
        ));
    }
    Ok(())
}

/// Validates every entry listed by `tar -tzf` to prevent path traversal or stray files outside `Cooee.app`.
pub(crate) fn validate_tar_entries(listing: &str) -> Result<(), String> {
    let mut count = 0usize;
    for raw in listing.lines() {
        let entry = raw.trim();
        if entry.is_empty() {
            continue;
        }
        let cleaned = entry.strip_prefix("./").unwrap_or(entry);
        if cleaned.is_empty() || cleaned == "." {
            continue;
        }
        let path = Path::new(cleaned);
        if path.is_absolute() {
            return Err(format!("refusing absolute tar entry: {entry}"));
        }
        let mut comps = path.components();
        let Some(first) = comps.next() else {
            return Err(format!("invalid tar entry: {entry}"));
        };
        if first != Component::Normal(OsStr::new(APP_BUNDLE_NAME)) {
            return Err(format!(
                "refusing tar entry outside {APP_BUNDLE_NAME}: {entry}"
            ));
        }
        for comp in comps {
            if !matches!(comp, Component::Normal(_) | Component::CurDir) {
                return Err(format!("refusing unsafe tar path component in: {entry}"));
            }
        }
        count += 1;
    }
    if count == 0 {
        return Err("update archive is empty".to_owned());
    }
    Ok(())
}

/// Runs `tar -tzf` and returns the listing for path validation.
pub(crate) fn list_tar_entries(tarball: &Path) -> io::Result<String> {
    let out = Command::new("/usr/bin/tar")
        .arg("-tzf")
        .arg(tarball)
        .output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(io::Error::other(format!(
            "tar -tzf failed: {}",
            stderr.trim()
        )));
    }
    String::from_utf8(out.stdout).map_err(io::Error::other)
}
