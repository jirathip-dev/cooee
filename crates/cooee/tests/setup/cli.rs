use std::{env, fs, process::Command};

use crate::support::owned;

const BIN: &str = env!("CARGO_BIN_EXE_cooee");

#[test]
fn version() {
    let out = Command::new(BIN).arg("--version").output().unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("cooee {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn unknown_args_and_config_keys_fail() {
    for args in [
        &["serv"][..],
        &[concat!("plu", "gin"), "list"],
        &["layout", "check"],
    ] {
        assert_eq!(
            Command::new(BIN).args(args).output().unwrap().status.code(),
            Some(2),
            "{args:?}"
        );
    }
    let config =
        owned(env::temp_dir().join(format!("cooee-bad-config-{}.toml", std::process::id())));
    fs::write(&config, "prot = 1\n").unwrap();
    let out = Command::new(BIN)
        .arg("serve")
        .arg("--config")
        .arg(&config)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown field `prot`"));
}

#[test]
fn help_prints_the_usage_line_of_every_command() {
    let out = Command::new(BIN).arg("--help").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let usage = String::from_utf8(out.stdout).unwrap();
    for word in [
        "agent add",
        "config migrate",
        "devices",
        "doctor",
        "export",
        "install",
        "mcp ls",
        "pair",
        "perf",
        "secrets",
        "send",
        "serve",
        "setup",
        "skill add",
        "update",
    ] {
        assert!(usage.contains(word), "{word} not in {usage}");
    }
    assert!(!usage.contains("layout"), "{usage}");
}
