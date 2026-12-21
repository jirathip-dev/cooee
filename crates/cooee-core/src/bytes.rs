//! Hashes, random bytes and private atomic writes: what every store and settings file is written with.

use std::{
    fmt::Write as _,
    fs,
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

/// SHA-256 of `data`, lowercase hex.
#[must_use]
pub fn sha256(data: &[u8]) -> String {
    use sha2::Digest;
    hex(&sha2::Sha256::digest(data))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        write!(s, "{b:02x}").ok();
        s
    })
}

/// `n` bytes from `/dev/urandom`.
pub fn random(n: usize) -> io::Result<Vec<u8>> {
    let mut b = vec![0; n];
    fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b)
}

/// The lock beside `path`: its whole name and `.lock`, so no sibling of another extension shares it.
#[must_use]
pub(crate) fn lock_of(path: &Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".lock");
    name.into()
}

/// Opens the lock beside `path` ([`lock_of`]), owner-only, to be locked. An older, wider one is narrowed; one this
/// user can't narrow (another user's) is used as it is, since locking it needs no more. It stays: removing it
/// while another process waits on it would let a third lock a fresh file.
pub(crate) fn lock_file(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(path.parent().unwrap_or(path))?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(lock_of(path))?;
    match lock.set_permissions(fs::Permissions::from_mode(0o600)) {
        Err(e) if e.kind() != io::ErrorKind::PermissionDenied => Err(e),
        _ => Ok(lock),
    }
}

/// Replaces `path` with `bytes`, mode 0600: a temp file of its own (its whole name plus process and write, so
/// concurrent writers and same-stem files never share one) fsynced and renamed over it. A failed write leaves no
/// temp file behind.
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    // A bare file name's parent is "", which can't be opened to sync: it is the current folder.
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let n = WRITES.fetch_add(1, Ordering::Relaxed);
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".tmp-{}-{n}", std::process::id()));
    let tmp = dir.join(name);
    let placed = place(&tmp, path, bytes);
    if placed.is_err() {
        fs::remove_file(&tmp).ok();
    }
    placed?;
    sync_dir(dir)
}

fn place(tmp: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(tmp)?;
    f.write_all(bytes)?;
    sync_file(&f)?;
    fs::rename(tmp, path)
}

/// Flushes `file` to durable storage in production; unit tests skip physical disk `F_FULLFSYNC` flushes.
#[cfg(not(test))]
pub(crate) fn sync_file(file: &fs::File) -> io::Result<()> {
    file.sync_all()
}

/// Flushes `file` to durable storage in production; unit tests skip physical disk `F_FULLFSYNC` flushes.
#[cfg(test)]
#[allow(
    clippy::unnecessary_wraps,
    reason = "matches the non-test io::Result<()> signature"
)]
pub(crate) fn sync_file(_file: &fs::File) -> io::Result<()> {
    Ok(())
}

/// Flushes directory metadata to durable storage in production; unit tests skip physical disk `F_FULLFSYNC` flushes.
#[cfg(not(test))]
pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    fs::File::open(dir)?.sync_all()
}

/// Flushes directory metadata to durable storage in production; unit tests skip physical disk `F_FULLFSYNC` flushes.
#[cfg(test)]
#[allow(
    clippy::unnecessary_wraps,
    reason = "matches the non-test io::Result<()> signature"
)]
pub(crate) fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn sha256_is_lowercase_hex_and_a_private_write_is_0600() {
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(random(16).map(|b| b.len()).ok(), Some(16));
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-bytes-{}", std::process::id())),
        );
        let path = dir.join("a/b.json");
        write_private(&path, b"{}").unwrap();
        write_private(&path, b"[]").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"[]");
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        // Exercise the real file and directory fsync syscalls directly once.
        fs::File::open(&path).unwrap().sync_all().unwrap();
        fs::File::open(path.parent().unwrap())
            .unwrap()
            .sync_all()
            .unwrap();
    }

    #[test]
    fn a_failed_private_write_leaves_no_temp_file_and_same_stems_stay_apart() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-bytes-tmp-{}", std::process::id())),
        );
        // Renaming a file over a folder fails, after the temp file was written.
        fs::create_dir_all(dir.join("a.txt")).unwrap();
        assert!(write_private(&dir.join("a.txt"), b"x").is_err());
        write_private(&dir.join("a.png"), b"p").unwrap();
        let mut names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["a.png", "a.txt"]);
        assert_eq!(fs::read(dir.join("a.png")).unwrap(), b"p");
    }

    #[test]
    fn a_private_write_to_a_bare_file_name_lands_in_the_current_folder() {
        let name = format!("cooee-bare-{}.tmp", std::process::id());
        let path = Path::new(&name);
        let wrote = write_private(path, b"x");
        let read = fs::read(path);
        fs::remove_file(path).ok();
        wrote.unwrap();
        assert_eq!(read.unwrap(), b"x");
    }
}
