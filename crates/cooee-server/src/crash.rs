//! The crash log: a panic anywhere in the server appends its time, thread, place and backtrace to
//! `<data>/crash.log` (owner-only) before the default hook runs, and `/api/v1/status` reports the last one.
//! The log is rotated to `crash.log.1` once it passes [`ROTATE`] bytes, and `last` reads only its tail.

use std::{
    backtrace::Backtrace,
    fs,
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::OpenOptionsExt,
    panic::PanicHookInfo,
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// The crash log's name in the data folder.
pub const FILE: &str = "crash.log";

/// The size past which the next panic first moves the log to `crash.log.1` (replacing the older one).
pub(crate) const ROTATE: u64 = 1024 * 1024;

/// How much of the log's end `last` reads first.
const TAIL: u64 = 64 * 1024;

static LOG: OnceLock<PathBuf> = OnceLock::new();

/// From now on, logs each panic to `data`'s crash log (once per process; a later call keeps the first folder).
pub fn catch(data: &Path) {
    if LOG.set(data.join(FILE)).is_err() {
        return;
    }
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(path) = LOG.get() {
            write(path, info, crate::now());
        }
        default(info);
    }));
}

fn entry(info: &PanicHookInfo<'_>, at: u64) -> String {
    let what = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".to_owned());
    let place = info
        .location()
        .map_or_else(String::new, |l| format!(" at {}:{}", l.file(), l.line()));
    let thread = std::thread::current();
    let name = thread.name().unwrap_or("(unnamed)");
    let trace = Backtrace::force_capture();
    format!("--- {at} panic in {name}{place}: {what}\n{trace}\n")
}

fn rotate(path: &Path) {
    if fs::metadata(path).is_ok_and(|m| m.len() > ROTATE) {
        drop(fs::rename(path, path.with_extension("log.1")));
    }
}

fn write(path: &Path, info: &PanicHookInfo<'_>, at: u64) {
    rotate(path);
    let opened = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path);
    if let Ok(mut f) = opened {
        drop(f.write_all(entry(info, at).as_bytes()));
    }
}

/// The last `--- <at>` header in `text`.
fn header(text: &str) -> Option<u64> {
    text.lines()
        .rev()
        .find_map(|l| l.strip_prefix("--- ")?.split(' ').next()?.parse().ok())
}

/// The log's last `from_end` bytes (all of it when shorter), as text.
fn tail(f: &mut fs::File, len: u64, from_end: u64) -> Option<String> {
    f.seek(SeekFrom::Start(len.saturating_sub(from_end))).ok()?;
    let mut bytes = Vec::new();
    f.take(from_end).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// When the crash log in `data` last logged a panic (Unix ms; 0: never). Blocking: reads the log's tail, and
/// all of it (bounded by [`ROTATE`]) only when the last entry is longer than the tail.
#[must_use]
pub fn last(data: &Path) -> u64 {
    let Ok(mut f) = fs::File::open(data.join(FILE)) else {
        return 0;
    };
    let len = f.metadata().map_or(0, |m| m.len());
    let found = tail(&mut f, len, TAIL).and_then(|t| header(&t));
    found
        .or_else(|| {
            (len > TAIL)
                .then(|| tail(&mut f, len, len))
                .flatten()
                .and_then(|t| header(&t))
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_logged_panic_is_the_last_crash() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-crash-{}", std::process::id())),
        );
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(last(&dir), 0);
        fs::write(
            dir.join(FILE),
            "--- 5 panic in main: a\nbt\n--- 9 panic in w at x.rs:1: b\n",
        )
        .unwrap();
        assert_eq!(last(&dir), 9);
    }

    #[test]
    fn a_long_log_is_read_from_its_tail_and_rotated() {
        let dir = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-crash-tail-{}", std::process::id())),
        );
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        let filler = "bt\n".repeat(usize::try_from(TAIL).unwrap());
        fs::write(
            &path,
            format!("--- 5 panic: a\n{filler}--- 7 panic: b\n{filler}"),
        )
        .unwrap();
        // The last header is further back than the tail: still found.
        assert_eq!(last(&dir), 7);
        fs::write(&path, "x".repeat(usize::try_from(ROTATE).unwrap() + 1)).unwrap();
        rotate(&path);
        assert!(!path.exists());
        assert!(dir.join("crash.log.1").exists());
        assert_eq!(last(&dir), 0);
        fs::remove_dir_all(&dir).ok();
    }
}
