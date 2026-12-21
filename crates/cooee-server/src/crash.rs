//! The crash log: a panic or fatal error appends one [`CrashRecord`] JSON line to
//! `~/.local/state/cooee/crashes.jsonl` (owner-only, single write, <= 8 KiB) and appends the human-readable
//! backtrace to `<data>/crash.log` before the default hook runs; `/status` and `/api/v1/status` report the last one.

use std::{
    backtrace::Backtrace,
    fs,
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    panic::PanicHookInfo,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use cooee_core::ops::{CRASHES_FILE, CrashKind, CrashRecord};

/// The legacy text crash log's name in the data folder.
pub const FILE: &str = "crash.log";

/// The crash JSONL log's filename (`~/.local/state/cooee/crashes.jsonl`).
pub(crate) const JSONL_FILE: &str = CRASHES_FILE;

/// The size past which the next crash first moves the log to `*.1` (replacing the older one).
pub(crate) const ROTATE: u64 = 1024 * 1024;

/// How much of the log's end `last` reads first.
const TAIL: u64 = 64 * 1024;

struct Targets {
    legacy: PathBuf,
    jsonl: PathBuf,
    shared: Option<PathBuf>,
    instance: Option<String>,
}

static LOG: OnceLock<Targets> = OnceLock::new();

fn default_jsonl(data: &Path) -> PathBuf {
    cooee_core::Config::shared_state_dir()
        .map_or_else(|| data.join(JSONL_FILE), |dir| dir.join(JSONL_FILE))
}

/// From now on, logs each panic to `data`'s crash log and the default JSONL log (once per process).
pub fn catch(data: &Path) {
    catch_at(data, default_jsonl(data));
}

/// From now on, logs each panic and fatal error for `config`'s instance, writing to both the
/// instance's own crash log and the shared generic monitoring log (`~/.local/state/cooee/crashes.jsonl`).
pub(crate) fn catch_for(config: &cooee_core::Config, data: &Path) {
    let jsonl = config
        .state_dir()
        .map_or_else(|| data.join(JSONL_FILE), |dir| dir.join(JSONL_FILE));
    let shared = cooee_core::Config::shared_state_dir()
        .map(|dir| dir.join(JSONL_FILE))
        .filter(|path| path != &jsonl);
    let instance = (!config.instance.is_empty() && config.instance != cooee_core::ops::SERVICE)
        .then(|| config.instance.clone());
    catch_with(data, jsonl, shared, instance);
}

/// From now on, logs each panic to `data/crash.log` and `jsonl` (once per process; a later call keeps the first).
pub fn catch_at(data: &Path, jsonl: PathBuf) {
    catch_with(data, jsonl, None, None);
}

fn catch_with(data: &Path, jsonl: PathBuf, shared: Option<PathBuf>, instance: Option<String>) {
    let targets = Targets {
        legacy: data.join(FILE),
        jsonl,
        shared,
        instance,
    };
    if LOG.set(targets).is_err() {
        return;
    }
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(targets) = LOG.get() {
            let at = crate::now();
            let trace = Backtrace::force_capture().to_string();
            let record = panic_record(info, at, &trace).with_instance(targets.instance.as_deref());
            record_all(targets, &record);
            write_legacy(&targets.legacy, info, at, &trace);
        }
        default(info);
    }));
}

/// Records a fatal crash (`kind: "crash"`) to the registered JSONL crash log(s).
pub fn record_fatal(fingerprint: &str, message: &str, detail: Option<&str>) {
    if let Some(targets) = LOG.get() {
        let record = CrashRecord::new(
            CrashKind::Crash,
            crate::now(),
            env!("CARGO_PKG_VERSION"),
            Some(fingerprint),
            message,
            detail,
            std::process::id(),
        )
        .with_instance(targets.instance.as_deref());
        record_all(targets, &record);
    }
}

fn record_all(targets: &Targets, record: &CrashRecord) {
    record_to(&targets.jsonl, record);
    if let Some(shared) = &targets.shared {
        record_to(shared, record);
    }
}

/// Opens `path` for reading and appending, enforcing owner-only (`0o600`) permissions even on
/// pre-existing files (where `OpenOptionsExt::mode` alone has no effect).
fn open_owner_only(path: &Path) -> Option<fs::File> {
    let f = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .mode(0o600)
        .open(path)
        .ok()?;
    f.set_permissions(fs::Permissions::from_mode(0o600)).ok()?;
    Some(f)
}

fn ends_without_newline(f: &mut fs::File, len: u64) -> bool {
    if len == 0 || f.seek(SeekFrom::Start(len - 1)).is_err() {
        return false;
    }
    let mut byte = [0_u8; 1];
    f.read_exact(&mut byte).is_ok() && byte != *b"\n"
}

fn find_last_line_start(f: &mut fs::File, len: u64) -> Option<u64> {
    const CHUNK: u64 = 8192;
    let mut end = len;
    while end > 0 {
        let start = end.saturating_sub(CHUNK);
        let chunk_len = usize::try_from(end - start).ok()?;
        f.seek(SeekFrom::Start(start)).ok()?;
        let mut buf = vec![0_u8; chunk_len];
        f.read_exact(&mut buf).ok()?;
        if let Some(pos) = buf.iter().rposition(|&b| b == b'\n') {
            let offset = u64::try_from(pos).ok()?;
            return start.checked_add(offset)?.checked_add(1);
        }
        end = start;
    }
    Some(0)
}

fn read_range(f: &mut fs::File, start: u64, end: u64) -> Option<Vec<u8>> {
    let len = end.checked_sub(start)?;
    if len > TAIL {
        return None;
    }
    let count = usize::try_from(len).ok()?;
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = vec![0_u8; count];
    f.read_exact(&mut buf).ok()?;
    Some(buf)
}

/// Recovers an interrupted final JSONL line in `f` before appending a new record.
///
/// If the file is non-empty and lacks a trailing `\n`:
/// - When the trailing bytes form a valid [`CrashRecord`], keeps them and returns `true` so the
///   caller prepends `\n`.
/// - Otherwise (an interrupted write), truncates `f` back to the end of the last complete line
///   (or `0` if none) and returns `false` (falling back to `true` if truncation fails).
fn recover_jsonl_tail(f: &mut fs::File) -> bool {
    let Ok(len) = f.seek(SeekFrom::End(0)) else {
        return false;
    };
    if len == 0 || !ends_without_newline(f, len) {
        return false;
    }
    let Some(line_start) = find_last_line_start(f, len) else {
        return true;
    };
    let tail_valid = read_range(f, line_start, len)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| CrashRecord::parse_line(&text))
        .is_some();
    if tail_valid {
        return true;
    }
    f.set_len(line_start).is_err()
}

/// Appends one `CrashRecord` JSON line to `jsonl` (owner-only `0o600`, single `write_all`, rotated past [`ROTATE`]).
fn record_to(jsonl: &Path, record: &CrashRecord) {
    if let Some(parent) = jsonl.parent().filter(|p| !p.as_os_str().is_empty()) {
        drop(fs::create_dir_all(parent));
    }
    rotate_suffix(jsonl, "jsonl.1");
    if let Some(mut f) = open_owner_only(jsonl) {
        let mut line = record.to_json_line();
        if recover_jsonl_tail(&mut f) {
            line.insert(0, '\n');
        }
        drop(f.write_all(line.as_bytes()));
    }
}

fn panic_message(info: &PanicHookInfo<'_>) -> String {
    info.payload()
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".to_owned())
}

fn panic_record(info: &PanicHookInfo<'_>, at: u64, trace: &str) -> CrashRecord {
    let what = panic_message(info);
    let fp = info
        .location()
        .map(|l| format!("{}:{}", l.file(), l.line()));
    CrashRecord::new(
        CrashKind::Panic,
        at,
        env!("CARGO_PKG_VERSION"),
        fp.as_deref(),
        &what,
        Some(trace),
        std::process::id(),
    )
}

fn legacy_entry(info: &PanicHookInfo<'_>, at: u64, trace: &str) -> String {
    let what = panic_message(info);
    let place = info
        .location()
        .map_or_else(String::new, |l| format!(" at {}:{}", l.file(), l.line()));
    let thread = std::thread::current();
    let name = thread.name().unwrap_or("(unnamed)");
    format!("--- {at} panic in {name}{place}: {what}\n{trace}\n")
}

fn rotate(path: &Path) {
    rotate_suffix(path, "log.1");
}

fn rotate_suffix(path: &Path, ext: &str) {
    if fs::metadata(path).is_ok_and(|m| m.len() > ROTATE) {
        drop(fs::rename(path, path.with_extension(ext)));
    }
}

fn write_legacy(path: &Path, info: &PanicHookInfo<'_>, at: u64, trace: &str) {
    rotate(path);
    if let Some(mut f) = open_owner_only(path) {
        let mut entry = legacy_entry(info, at, trace);
        if f.seek(SeekFrom::End(0))
            .is_ok_and(|len| ends_without_newline(&mut f, len))
        {
            entry.insert(0, '\n');
        }
        drop(f.write_all(entry.as_bytes()));
    }
}

/// The last `--- <at>` header in `text`.
fn header(text: &str) -> Option<u64> {
    text.lines()
        .rev()
        .find_map(|l| l.strip_prefix("--- ")?.split(' ').next()?.parse().ok())
}

/// The last `CrashRecord` timestamp (Unix ms) in `text` belonging to `instance`.
fn last_jsonl_ts_for(text: &str, instance: &str) -> Option<u64> {
    text.lines().rev().find_map(|l| {
        let rec = CrashRecord::parse_line(l)?;
        rec.matches_instance(instance).then(|| rec.at_ms())?
    })
}

/// The log's last `from_end` bytes (all of it when shorter), as text.
fn tail(f: &mut fs::File, len: u64, from_end: u64) -> Option<String> {
    f.seek(SeekFrom::Start(len.saturating_sub(from_end))).ok()?;
    let mut bytes = Vec::new();
    f.take(from_end).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn scan_last(path: &Path, parse: impl Fn(&str) -> Option<u64>) -> u64 {
    let Ok(mut f) = fs::File::open(path) else {
        return 0;
    };
    let len = f.metadata().map_or(0, |m| m.len());
    let found = tail(&mut f, len, TAIL).and_then(|t| parse(&t));
    found
        .or_else(|| {
            (len > TAIL)
                .then(|| tail(&mut f, len, len))
                .flatten()
                .and_then(|t| parse(&t))
        })
        .unwrap_or(0)
}

/// When `data`'s crash logs (`data/crashes.jsonl` and `data/crash.log`) last logged a crash (Unix ms; 0: never).
#[must_use]
pub fn last(data: &Path) -> u64 {
    last_at(data, &data.join(JSONL_FILE))
}

/// When either `jsonl` (`crashes.jsonl`) or `data/crash.log` last logged a crash for the default instance (Unix ms; 0: never).
#[must_use]
pub fn last_at(data: &Path, jsonl: &Path) -> u64 {
    last_for(data, jsonl, cooee_core::ops::SERVICE)
}

/// When either `jsonl` (`crashes.jsonl`) or `data/crash.log` last logged a crash for `instance` (Unix ms; 0: never).
#[must_use]
pub(crate) fn last_for(data: &Path, jsonl: &Path, instance: &str) -> u64 {
    let jsonl_ts = scan_last(jsonl, |t| last_jsonl_ts_for(t, instance));
    let legacy_ts = scan_last(&data.join(FILE), header);
    jsonl_ts.max(legacy_ts)
}

#[cfg(test)]
mod tests;
