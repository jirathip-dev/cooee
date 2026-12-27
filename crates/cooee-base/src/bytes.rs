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

/// `bytes` in lowercase hex.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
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

#[must_use]
pub fn lock_of(path: &Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".lock");
    name.into()
}

/// Opens the lock beside `path` ([`lock_of`]), owner-only, to be locked, narrowing an older, wider one it may change.
pub fn lock_file(path: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(path.parent().unwrap_or(path))?;
    open_lock(path)
}

/// Holds `path`'s lock ([`lock_file`]) until the returned file is dropped, waiting for any other thread or process that has it; taking it twice in one call chain never returns.
pub fn locked(path: &Path) -> io::Result<fs::File> {
    let lock = lock_file(path)?;
    lock.lock()?;
    Ok(lock)
}

/// [`locked`] for a file whose folder must be there already: `NotFound` when it is gone, never made again.
pub fn locked_inside(path: &Path) -> io::Result<fs::File> {
    let lock = open_lock(path)?;
    lock.lock()?;
    Ok(lock)
}

/// [`locked_inside`] without waiting: `WouldBlock` when another has it.
pub fn try_locked_inside(path: &Path) -> io::Result<fs::File> {
    let lock = open_lock(path)?;
    lock.try_lock()?;
    Ok(lock)
}

fn open_lock(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::PermissionsExt;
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

/// Replaces `path` with `bytes`, mode 0600: a temp file of its own (its whole name plus process and write, so concurrent writers and same-stem files never share one) fsynced and renamed over it.
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(folder(path))?;
    write_inside(path, bytes)
}

/// Makes `path` with `bytes`, mode 0600: `AlreadyExists`, and nothing written, when anything is there, a link to a missing file too.
pub fn create_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    let written = f.write_all(bytes).and_then(|()| sync_file(&f));
    if written.is_err() {
        fs::remove_file(path).ok();
    }
    written?;
    sync_dir(folder(path))
}

fn folder(path: &Path) -> &Path {
    path.parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// [`write_private`] for a file whose folder must be there already: `NotFound` when it is gone, never made again.
pub fn write_inside(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let dir = folder(path);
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

/// Whether a write reaches durable storage before it is told done: always in a release.
pub const SYNCS: bool = !cfg!(any(test, all(feature = "unsynced", debug_assertions)));

/// Flushes `file` to durable storage, where [`SYNCS`].
pub fn sync_file(file: &fs::File) -> io::Result<()> {
    if SYNCS { file.sync_all() } else { Ok(()) }
}

/// Flushes `dir`'s metadata to durable storage, where [`SYNCS`].
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    if SYNCS {
        fs::File::open(dir)?.sync_all()
    } else {
        Ok(())
    }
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
    fn a_private_file_is_made_only_where_nothing_is() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-bytes-new-{}", std::process::id())),
        );
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        let (path, target) = (dir.join("a.toml"), dir.join("gone.toml"));
        std::os::unix::fs::symlink(&target, dir.join("link.toml")).unwrap();
        create_private(&path, b"x").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        for there in [&path, &dir.join("link.toml")] {
            let why = create_private(there, b"y").unwrap_err();
            assert_eq!(why.kind(), io::ErrorKind::AlreadyExists);
        }
        assert_eq!(fs::read(&path).unwrap(), b"x");
        assert!(!target.exists());
    }

    #[test]
    fn a_held_lock_keeps_others_out_until_dropped_and_a_gone_folder_stays_gone() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-bytes-lock-{}", std::process::id())),
        );
        let path = dir.join("a.toml");
        assert_eq!(
            locked_inside(&path).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            write_inside(&path, b"x").unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert!(!dir.exists());
        let held = locked(&path).unwrap();
        let other = lock_file(&path).unwrap();
        assert!(matches!(
            other.try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
        assert_eq!(
            try_locked_inside(&path).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        drop(held);
        other.try_lock().unwrap();
        drop(other);
        locked_inside(&path).unwrap();
        write_inside(&path, b"x").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"x");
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
