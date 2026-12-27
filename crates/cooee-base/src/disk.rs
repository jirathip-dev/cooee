mod patch;

use std::{
    fmt::Write as _,
    fs,
    io::{self, Read as _},
    path::Path,
    time::UNIX_EPOCH,
};

pub use patch::patch;

/// A save refused: its files changed on disk since they were read.
#[derive(Debug, thiserror::Error)]
#[error("{0} changed on disk, reload")]
pub struct Stale(pub String);

/// The version of `files` as they are on disk: from each one's mtime, size and content hash, or that it is missing, or there but not readable.
#[must_use]
pub fn version<const N: usize>(files: &[impl AsRef<Path>; N]) -> String {
    read(files).1
}

/// What each of `files` holds, with the [`version`] of just those bytes: a save landing meanwhile never gives old bytes its new version.
#[must_use]
pub fn read<const N: usize>(files: &[impl AsRef<Path>; N]) -> ([io::Result<Vec<u8>>; N], String) {
    let mut all = String::new();
    let held = files.each_ref().map(|f| {
        let one = opened(f.as_ref());
        let (nanos, size, hash) = one.as_ref().map_or_default(|(m, b)| {
            let since = m.modified().ok();
            let since = since.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            (since.map_or(0, |d| d.as_nanos()), m.len(), crate::sha256(b))
        });
        let unread = one.as_ref().err().map(io::Error::kind);
        match unread.filter(|k| *k != io::ErrorKind::NotFound) {
            Some(why) => writeln!(all, "unread: {why:?}").ok(),
            None => writeln!(all, "{nanos}:{size}:{hash}").ok(),
        };
        one.map(|(_, b)| b)
    });
    let version = crate::sha256(all.as_bytes()).chars().take(16).collect();
    (held, version)
}

/// The text at `path`, none when nothing is there; a link to a missing file is there, so an error like any other file that can't be read.
pub fn text(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path).map_err(|e| unopened(path, e)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        text => text.map(Some),
    }
}

fn unopened(path: &Path, e: io::Error) -> io::Error {
    if e.kind() == io::ErrorKind::NotFound && fs::symlink_metadata(path).is_ok() {
        return io::Error::other("a link to a file that isn't there");
    }
    e
}

fn opened(path: &Path) -> io::Result<(fs::Metadata, Vec<u8>)> {
    let mut file = fs::File::open(path).map_err(|e| unopened(path, e))?;
    let (meta, mut bytes) = (file.metadata()?, Vec::new());
    file.read_to_end(&mut bytes)?;
    Ok((meta, bytes))
}
