use std::os::unix::fs::PermissionsExt;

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

#[test]
fn jsonl_crash_record_is_owner_only_and_updates_last_at() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-crash-jsonl-{}", std::process::id())),
    );
    fs::create_dir_all(&dir).unwrap();
    let jsonl = dir.join("state").join(JSONL_FILE);
    assert_eq!(last_at(&dir, &jsonl), 0);

    let rec = CrashRecord::new(
        CrashKind::Crash,
        1_797_239_523_000,
        "0.1.0",
        Some("cooee-server:serve"),
        "bind failed",
        Some("addr in use"),
        77,
    );
    record_to(&jsonl, &rec);
    let mode = fs::metadata(&jsonl).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    assert_eq!(last_at(&dir, &jsonl), 1_797_239_523_000);

    let text = fs::read_to_string(&jsonl).unwrap();
    let parsed = CrashRecord::parse_line(&text).unwrap();
    assert_eq!(parsed.kind, CrashKind::Crash);
    assert_eq!(parsed.fingerprint.as_deref(), Some("cooee-server:serve"));
    assert_eq!(parsed.version.as_deref(), Some("0.1.0"));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn named_instance_crashes_stay_isolated_while_mirroring_to_shared_monitoring_log() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-crash-instances-{}", std::process::id())),
    );
    let shared = dir.join("state").join("cooee").join(JSONL_FILE);
    let alpha_jsonl = dir
        .join("state")
        .join("cooee")
        .join("alpha")
        .join(JSONL_FILE);
    let beta_jsonl = dir
        .join("state")
        .join("cooee")
        .join("beta")
        .join(JSONL_FILE);
    let (default_data, alpha_data, beta_data) = (
        dir.join("data-cooee"),
        dir.join("data-alpha"),
        dir.join("data-beta"),
    );
    for d in [&default_data, &alpha_data, &beta_data] {
        fs::create_dir_all(d).unwrap();
    }

    let targets = Targets {
        legacy: alpha_data.join(FILE),
        jsonl: alpha_jsonl.clone(),
        shared: Some(shared.clone()),
        instance: Some("alpha".to_owned()),
    };
    let rec = CrashRecord::new(
        CrashKind::Crash,
        1_797_239_523_000,
        "0.1.0",
        Some("cooee-server:serve"),
        "alpha bind failed",
        None,
        88,
    )
    .with_instance(targets.instance.as_deref());
    record_all(&targets, &rec);

    assert_eq!(
        last_for(&alpha_data, &alpha_jsonl, "alpha"),
        1_797_239_523_000
    );
    assert_eq!(last_for(&beta_data, &beta_jsonl, "beta"), 0);
    assert_eq!(last_for(&default_data, &shared, "cooee"), 0);

    let shared_text = fs::read_to_string(&shared).unwrap();
    let parsed = CrashRecord::parse_line(&shared_text).unwrap();
    assert_eq!(parsed.instance.as_deref(), Some("alpha"));
    assert_eq!(parsed.message, "alpha bind failed");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn existing_world_readable_crash_logs_are_tightened_to_owner_only() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-crash-perms-{}", std::process::id())),
    );
    fs::create_dir_all(&dir).unwrap();
    let jsonl = dir.join(JSONL_FILE);
    fs::write(&jsonl, br#"{"kind":"crash""#).unwrap();
    fs::set_permissions(&jsonl, fs::Permissions::from_mode(0o644)).unwrap();

    let rec = CrashRecord::new(
        CrashKind::Crash,
        1_797_239_523_000,
        "0.1.0",
        Some("serve"),
        "bind failed",
        None,
        11,
    );
    record_to(&jsonl, &rec);

    assert_eq!(
        fs::metadata(&jsonl).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(last_at(&dir, &jsonl), 1_797_239_523_000);
    let text = fs::read_to_string(&jsonl).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1, "{text}");
    assert_eq!(CrashRecord::parse_line(lines[0]), Some(rec));

    let legacy = dir.join(FILE);
    fs::write(&legacy, "--- 5 panic in main: old").unwrap();
    fs::set_permissions(&legacy, fs::Permissions::from_mode(0o644)).unwrap();
    let mut f = open_owner_only(&legacy).unwrap();
    assert_eq!(
        fs::metadata(&legacy).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let len = f.seek(SeekFrom::End(0)).unwrap();
    assert!(ends_without_newline(&mut f, len));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn interrupted_jsonl_tail_is_recovered_without_corrupting_next_record() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-crash-recover-{}", std::process::id())),
    );
    fs::create_dir_all(&dir).unwrap();
    let jsonl = dir.join(JSONL_FILE);
    let first = CrashRecord::new(
        CrashKind::Crash,
        1_797_239_523_000,
        "0.1.0",
        Some("serve"),
        "first crash",
        None,
        11,
    );
    let second = CrashRecord::new(
        CrashKind::Crash,
        1_797_239_599_000,
        "0.1.0",
        Some("serve"),
        "second crash",
        None,
        12,
    );

    // Valid line followed by an interrupted second line keeps the valid line and drops the broken tail.
    fs::write(
        &jsonl,
        format!("{}{{\"kind\":\"panic\"", first.to_json_line()),
    )
    .unwrap();
    record_to(&jsonl, &second);
    assert_eq!(last_at(&dir, &jsonl), 1_797_239_599_000);
    let text = fs::read_to_string(&jsonl).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert_eq!(CrashRecord::parse_line(lines[0]), Some(first.clone()));
    assert_eq!(CrashRecord::parse_line(lines[1]), Some(second.clone()));

    // Complete JSON record missing only its trailing newline is preserved on its own line.
    let without_nl = first.to_json_line();
    fs::write(&jsonl, without_nl.trim_end_matches('\n')).unwrap();
    record_to(&jsonl, &second);
    let text = fs::read_to_string(&jsonl).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert_eq!(CrashRecord::parse_line(lines[0]), Some(first));
    assert_eq!(CrashRecord::parse_line(lines[1]), Some(second));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn long_named_instances_preserve_identity_in_crash_logs() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-crash-long-instance-{}", std::process::id())),
    );
    fs::create_dir_all(&dir).unwrap();
    let shared = dir.join(JSONL_FILE);
    let prefix = "x".repeat(128);
    let inst_a = format!("{prefix}a");
    let inst_b = format!("{prefix}b");

    let rec_a = CrashRecord::new(
        CrashKind::Crash,
        1_797_239_600_000,
        "0.1.0",
        Some("serve"),
        "long instance crash",
        None,
        99,
    )
    .with_instance(Some(&inst_a));
    record_to(&shared, &rec_a);

    assert_eq!(last_for(&dir, &shared, &inst_a), 1_797_239_600_000);
    assert_eq!(last_for(&dir, &shared, &inst_b), 0);
    assert_eq!(last_for(&dir, &shared, &prefix), 0);
    assert_eq!(last_for(&dir, &shared, cooee_core::ops::SERVICE), 0);

    fs::remove_dir_all(&dir).ok();
}
