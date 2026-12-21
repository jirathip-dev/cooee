//! Integration test verifying that the installed panic hook and fatal recorder write valid `CrashRecord` JSON lines.

use std::{fs, panic, path::PathBuf};

use cooee_core::ops::{CrashKind, CrashRecord, MAX_RECORD_BYTES};
use serde_json::Value;

fn check_panic_line(obj: &serde_json::Map<String, Value>, line: &str) {
    assert!(line.len() < MAX_RECORD_BYTES);
    let mut keys: Vec<&str> = obj.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "at",
            "detail",
            "fingerprint",
            "kind",
            "message",
            "pid",
            "service",
            "title",
            "version",
        ]
    );
    let field = |k: &str| obj.get(k).and_then(Value::as_str);
    assert_eq!(field("kind"), Some("panic"));
    assert_eq!(field("service"), Some("cooee"));
    assert_eq!(field("version"), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(field("message"), Some("boom from crash hook test"));
    assert!(field("title").is_some_and(|t| t.contains("boom from crash hook test")));
    assert!(field("fingerprint").is_some_and(|f| f.contains("crash_hook.rs:")));
    assert!(field("detail").is_some_and(|d| !d.is_empty()));
    assert!(
        obj.get("pid")
            .and_then(Value::as_u64)
            .is_some_and(|p| p > 0)
    );
    assert_eq!(
        CrashRecord::parse_line(line).map(|r| r.kind),
        Some(CrashKind::Panic)
    );
}

#[test]
fn panic_hook_and_fatal_recorder_write_generic_crash_records() {
    let dir = std::env::temp_dir().join(format!("cooee-crash-hook-{}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    let data = dir.join("data");
    let jsonl = dir.join("state").join("cooee").join("crashes.jsonl");
    fs::create_dir_all(&data).unwrap();

    cooee_server::crash::catch_at(&data, jsonl.clone());
    assert_eq!(cooee_server::crash::last_at(&data, &jsonl), 0);

    let caught = panic::catch_unwind(|| {
        panic!("boom from crash hook test");
    });
    assert!(caught.is_err());

    let text = fs::read_to_string(&jsonl).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1, "{text}");
    let raw: Value = serde_json::from_str(lines[0]).unwrap();
    check_panic_line(raw.as_object().unwrap(), lines[0]);

    let first_ts = cooee_server::crash::last_at(&data, &jsonl);
    assert!(first_ts > 0);
    assert!(
        PathBuf::from(&data)
            .join(cooee_server::crash::FILE)
            .exists()
    );

    cooee_server::crash::record_fatal(
        "cooee-server:serve",
        "address already in use",
        Some("127.0.0.1:4747"),
    );
    let text = fs::read_to_string(&jsonl).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    let fatal = CrashRecord::parse_line(lines[1]).unwrap();
    assert_eq!(fatal.kind, CrashKind::Crash);
    assert_eq!(fatal.fingerprint.as_deref(), Some("cooee-server:serve"));
    assert_eq!(fatal.message, "address already in use");
    assert_eq!(fatal.detail.as_deref(), Some("127.0.0.1:4747"));
    assert!(cooee_server::crash::last_at(&data, &jsonl) >= first_ts);

    drop(fs::remove_dir_all(&dir));
}
