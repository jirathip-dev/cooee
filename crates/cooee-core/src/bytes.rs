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

/// Replaces `path` with `bytes`, mode 0600: a temp file of its own (named by process and write, so concurrent writers never share one) fsynced and renamed over it.
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    // A bare file name's parent is "", which can't be opened to sync: it is the current folder.
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let n = WRITES.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("tmp-{}-{n}", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    fs::rename(&tmp, path)?;
    fs::File::open(dir)?.sync_all()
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
